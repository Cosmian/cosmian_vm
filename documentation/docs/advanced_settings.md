# Advanced settings

## Eviden VM logs

The logs of _Eviden VM_ are written in `journalctl` and can be accessed via `journalctl -exu cosmian_vm_agent`.

## Temporary folder

_Eviden VM_ also contains an encrypted RAMFS in `/var/lib/cosmian_vm/tmp`.

The data stored inside is volatile and will be deleted when rebooting the VM. The size of this directory is 500MB.

## Data protection on the filesystem

Out of the box, _Eviden VM_ filesystem is not entirely protected against the cloud provider.

However, there are two ways to store securely sensitive data:

- LUKS container
- RAMFS

## Encrypted folder

At the first start of `cosmian_vm_agent`, a [LUKS](https://man7.org/linux/man-pages/man8/cryptsetup.8.html) container is created at `/var/lib/cosmian_vm/container` (size=500MB).

This container is mounted into `/var/lib/cosmian_vm/data`. This directory can be used to store any sensitive data (ie: to store TLS certificate).

The password of the LUKS container is stored inside the LUKS itself, and can be used to migrate the container to another VM for example.

With _Eviden VM_ the LUKS is enrolled on the current TPM therefore the password won't be asked again, even at reboot.

To change the size of the container, create it again:

```console
cosmian_fstool --size 100GB --location /data/container
```

Define your own container size and save the container to an additional disk for back-up (`/data/container` in this example).

A prompt will invite you to set the password. Save this password as it could be useful if you want to migrate the container to another VM.

If you need to manage the container (extend its size, revoke the password, etc.), you can use `cryptsetup`.

The fields `ssl_certificate` and `ssl_private_key` could be relative paths. In that case, this is always relative to `/var/lib/cosmian_vm/`.

## Add measurement of scripts and configuration files

When using _Eviden VM_ with [RHEL](https://www.redhat.com/en/technologies/linux-platforms/enterprise-linux) distribution, [SELinux](https://www.redhat.com/en/topics/linux/what-is-selinux) is enabled and configured in enforced mode.
The SELinux module named `cosmiand` is present in _Eviden VM_ with 4 custom labels measured by Integrity Measurement Architecture (IMA):

- `cosmiand_exec_t` for Eviden VM related binaries which will transition to `cosmiand_t`
- `cosmiand_t` for daemons when the binary file is labeled with `cosmian_exec_t`
- `cosmiand_script_t` for any script file such as Python, Perl or shell scripts
- `cosmiand_conf_t` for Eviden VM configuration files

Because IMA only tracks binaries loaded in memory, `cosmiand_script_t` and `cosmiand_conf_t` allow to label specific files read by interpreters or applications.
It will ensure that these files are not modified after the snapshot.

To label a new file, use `semanage` and `restorecon` commands:

```console
# change SELinux context (always use absolute path)
semanage fcontext -a -t cosmiand_script_t "$(realpath my_script.py)"
# restore default context to apply the change (always use absolute path)
restorecon -v "$(realpath my_script.py)"
```

then you can see the new context with:

```console
$ ls -Z
system_u:object_r:cosmiand_script_t:s0 my_script.py
```

See [RHEL SELinux documentation](https://docs.redhat.com/en/documentation/red_hat_enterprise_linux/9/html-single/using_selinux/index#proc_providing-feedback-on-red-hat-documentation_using-selinux) for more details and advanced usage of SELinux.

## Eviden VM Agent lifecycle

_Eviden VM Agent_ can be started/restarted/stopped.

Start the agent:

```console
systemctl start cosmian_vm_agent
```

Restart the agent

```sh
systemctl restart cosmian_vm_agent
```

Stop the agent

```sh
systemctl stop cosmian_vm_agent
```

## Configure Eviden VM Agent

_Eviden VM Agent_ relies on a configuration file located at `/etc/cosmian_vm/agent.toml`.

A minimal configuration file is:

```toml title="/etc/cosmian_vm/agent.toml"
[agent]
host = "127.0.0.1"
port = 5555
ssl_certificate = "data/cert.pem"
ssl_private_key = "data/key.pem"
tpm_device = "/dev/tpmrm0"
```

By default, `cosmian_vm_agent` uses the port 5555 on localhost.

## Configure HTTPS with your own domain

On a fresh install, `cosmian_vm_agent` uses a self-signed certificate generated at the start of the service and set the `CommonName` of the certificate to the value of the machine hostname.

Therefore when using the CLI, `--allow-insecure-tls` must be added to ignore SSL errors (due to self-signed cert). This is not a good practice in production.

To enable HTTPS with trusted certs:

- Edit your DNS registry to point to that VM
- Create a trusted certificate using the method of your choice (_Let's encrypt_ for instance)
- Edit the `nginx` configuration file to point to the location of the TLS certificate and private key:

  ```nginx title="/etc/nginx/conf.d/default.conf"
  server {
          ...

          ssl_certificate /var/lib/cosmian_vm/data/cert.pem;
          ssl_certificate_key /var/lib/cosmian_vm/data/key.pem;
  }
  ```

- Edit the `cosmian_vm_agent` configuration file to point to the location of the TLS certificate and private key:

  ```toml title="/etc/cosmian_vm/agent.toml"
  [agent]
  ...
  ssl_certificate = "data/cert.pem"
  ssl_private_key = "data/key.pem"
  ```

- Restart both services

  ```console
  sudo systemctl restart nginx
  sudo systemctl restart cosmian_vm_agent
  ```

## Configure HTTPS with another certs

This configuration example sets the certificate from another application running in _Eviden VM_:

```toml title="/etc/cosmian_vm/agent.toml"
[agent]
host = "0.0.0.0"
port = 5555
ssl_certificate = "/etc/letsencrypt/live/app.company.com/fullchain.pem"
ssl_private_key = "/etc/letsencrypt/live/app.company.com/privkey.pem"
tpm_device = "/dev/tpmrm0"
```

**Note**: in this case, `fullchain.pem` and `privkey.pem` are not located in the LUKS (under `/var/lib/cosmian_vm/data/`) so they are stored in cleartext on the disk hence potentially accessible by the Cloud Provider.

If you want to store these certificate securely, move them into the LUKS and change the location in the `agent.toml` file (don't forget to do the same for Nginx if applicable) like this:

```toml title="/etc/cosmian_vm/agent.toml"
[agent]
...
ssl_certificate = "data/fullchain.pem" # equivalent to /var/lib/cosmian_vm/data/fullchain.pem
ssl_private_key = "data/privkey.pem"   # equivalent to /var/lib/cosmian_vm/data/privkey.pem
```

By setting a relative path, the agent will complete the path using the default mounted path for the LUKS, which is `/var/lib/cosmian_vm/data` ([read here](#data-protection-on-the-filesystem) for more information about LUKS setup).

## Snapshot deep dive

### Take a snapshot of the remote system

```console title="On the local machine"
cosmian_vm --url https://app.company.com snapshot
```

The snapshot is performed by `cosmian_vm_agent` to produce a single file with the trusted state of the machine at the current time.
This file is returned to the _Eviden VM CLI_ when using the subcommand `snapshot`.

The snapshot file is a JSON file containing:

- IMA measurement log at the current time
- List of all measured files and their corresponding hash (`sha256` by default)
- TEE metadata
- TPM metadata

Here is a sample:

```json
{
  "tee_policy":{
    "Sev":{
      "measurement":"73797518025d1d20e09efdf10e383cd0115e00562109b04ec577b5bd5d2ddab12f1f9ee22758f50a121355cf5aac6507",
      "report_data":"00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
      "family_id":"00000000000000000000000000000000",
      "image_id":"00000000000000000000000000000000",
      "guest_svn":0,
      "id_key_digest":"000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
      "author_key_digest":"000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000",
      "policy":196608,
      "report_id":"b6db1e43f868a4823f708df92942a0448750fc5c37f7a724bc49292ffd111e1a",
      "report_id_ma":"ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff"
    }
  },
  "tpm_policy":{
    "reset_count":15,
    "restart_count":0
  },
  "filehashes":[
    ["/snap/google-cloud-cli/187/platform/gsutil/third_party/mock/mock/__pycache__/__init__.cpython-39.pyc", "f708df92942a044875[...]abc"],
    ...
  ]
}
```

## Verification with multiple domains

Typically, the verification is done using the CLI as follow:

```console
cosmian_vm --url https://app.company.com verify \
        --snapshot cosmian_vm.snapshot
```

When verifying an Eviden VM you can also check that the TLS certificate of your services installed inside this VM are the one used when querying the Eviden VM Agent during the verification.

The goal is to verify your services currently running inside this Eviden VM.

To do so, use `--application` as many times as needed:

```console
cosmian_vm --url https://app.company.com verify \
        --snapshot cosmian_vm.snapshot \
        --application service1.company.com:3655 \
        --application service2.company.com
```

## Verification failure after reboot

Due to the IMA design, the VM cannot be trusted after a reboot.
Indeed the IMA is reset at each restart.

_Eviden VM_ uses the TPM to detect a VM reboot: if the reset counter differs from the one captured during the snapshot, the verification fails.

If this reboot is trusted (for instance it has been made by the system administrator), you just need to [ask for a new snapshot](#take-a-snapshot-of-the-remote-system).

If the reboot occurs without the system administrator consent, the VM should be investigated to detect any malicious modification.

## Eviden VM diff with an Ubuntu/RHEL base image

The modifications are related to the installation and the configuration of _Eviden VM_ software stack.
All the changes are performed using Packer and can be found in [`cosmian_vm` GitHub repository](https://github.com/Cosmian/cosmian_vm).

_Eviden VM_ image:

- contains the fully configured IMA
- contains the fully configured SELinux (RHEL only)
- disables the auto-update (see [Disabled auto-update](#disabled-auto-update))
- contains the fully configured `cosmian_vm_agent`

This is an abstract of the updated file tree:

```sh
.
├── etc
│   ├── apt
│   │    └── apt.conf.d
│   │       └── 10periodic
│   ├── cosmian_vm
│   │   └── agent.toml
│   ├── default
│   │   └── grub
│   ├── ima
│   │   └── ima-policy
│   └── systemd
│       └── system
│           └── cosmian_vm_agent.service
├── usr
│   └── local
│       └── bin
│           ├── cosmian_fstool
│           └── cosmian_vm_agent
└── var
    └── lib
        └── cosmian_vm
            ├── container   <--- LUKS container
            ├── tmp
            └── data        <--- LUKS container mounted
                ├── cert.pem
                └── cert.key
```

## Disabled auto-update

The verification performed by the _Eviden VM_ relies on the fact that once the snapshot has been made, the VM content shouldn't be altered. If any modification is detected, the VM is considered compromised.

An auto-update processing alters the VM and makes the comparison with the snapshot impossible.

You shall update the Eviden VM manually and create a new snapshot afterwards.

## Use a proxy in front of the Eviden VM Agent

Although it's technically possible to configure an HTTPS proxy in front of the _Eviden VM Agent_, it will prevent you from proceeding the verification through the CLI if you configure the proxy as an SSL forward.

Indeed, the TLS certificate configured in the _Eviden VM Agent_ is a part of the exchange with the TEE. To avoid any malicious software to send fake collaterals, the TLS certificate used to get these collaterals should be the same as the one configured in the _Eviden VM Agent_. This certificate should stay inside the _Eviden VM_.

If you use a proxy, the TLS tunnel, from the CLI to the agent, uses the certificate of the proxy and not the certificate of the agent. The verification will therefore fail, being not able to determine if it's a malicious or healthy behavior.

However, if you use a proxy as an SSL passthrough, it will work like a charm.

Here is an example with HAProxy:

```c
[...]

defaults
    mode                 tcp
    option               tcplog
    [...]

# Entrypoint of the ha_proxy listen on 443
frontend https-in
    # Do not decrypt ssl yet
    bind *:443

    tcp-request inspect-delay 60s
    tcp-request content accept if { req_ssl_hello_type 1 }
    use_backend 8d14ff4ac2d452c3.cosmian.io if { req_ssl_sni -i 8d14ff4ac2d452c3.cosmian.io }
    # No default backend: return an error as fallback

backend 8d14ff4ac2d452c3.cosmian.io
    server haproxy-app 162.19.91.151:27283 check
```

Other resources:

- [External Passthrough Load Balancers](https://cloud.google.com/load-balancing/docs/network)
- [AWS - Network Load Balancer](https://docs.aws.amazon.com/elasticloadbalancing/latest/network/introduction.html)
- [Azure Load Balancer](https://learn.microsoft.com/en-us/azure/load-balancer/)
