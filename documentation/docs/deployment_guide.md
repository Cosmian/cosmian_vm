# Getting started

!!! info "Eviden VM reminder"

    First, read detailed information about [Eviden VM](./index.md) or about [Eviden VM Agent and related software tools functioning](https://github.com/Cosmian/cosmian_vm).

    As a reminder, the Eviden VM's goal is to verify Confidential VM trustworthiness and integrity at anytime. This verification runs on the operating system where one or more applications have been installed.

    First, a snapshot is generated, freezing the state of the system and all executable files.

    Then, at anytime, a remote verification of the VM can be done using the Eviden VM CLI tool (`cosmian_vm`).

<p align="center">
  <img src="images/confidential_vm_setup_flow.drawio.svg" alt="setup flow">
</p>

The Eviden VM can be deployed on virtual machines that supports AMD SEV-SNP or Intel TDX technologies.

The following steps help to deploy an Eviden VM instance on any [supported cloud provider](./index.md#cloud-providers-support).

The Eviden VM contains a set of software to ensure trustworthiness of the executable environment of the VM.

Then, the deployment flow is the following:

- instantiate an **Eviden Confidential VM**,
- connect on this VM and install everything required for your application to run correctly,
- create for once a VM snapshot remotely using Eviden VM CLI,
- verify at anytime the integrity of the VM

## Instantiate Eviden VM on your favorite cloud provider 🚚

Go the Eviden marketplace webpage of the chosen cloud provider:

- [Eviden VM/KMS/AI on AWS Marketplace](https://aws.amazon.com/marketplace/search/results?searchTerms=cosmian)
- [Eviden VM/KMS/AI on Azure Marketplace](https://marketplace.microsoft.com/fr-fr/marketplace/apps?search=cosmian&page=1)
- [Eviden VM/KMS/AI on GCP Marketplace](https://console.cloud.google.com/marketplace/browse?hl=fr&q=Cosmian)

Select an OS, set an external IP and continue until the Eviden VM instance is spawned.

Here's the list of instance types by cloud provider

| Cloud provider | Azure             | GCP          | AWS           |
| -------------- | ----------------- | ------------ | ------------- |
| **AMD**        | **SNP**           | **SNP**      | **SNP**       |
|                | Standard_DCas_v5  | n2d-standard | M6a           |
|                | Standard_DCads_v5 |              | C6a           |
|                |                   |              | R6a           |
| **Intel**      | **TDX**           | **TDX**      | **TDX**       |
|                | DCes_v5-series    | c3-standard  | Not available |
|                | ECesv5-series     |              |               |
|                | (preview)         |              |               |

## Customize your VM 👩‍🔧

Connect to the spawned Eviden VM using SSH and install whatever is required for application and services to run (installing software and dependencies, setting-up configurations and services etc.).

For example, deploy an app and [setup it as a Linux service](#deploy-your-application-as-a-service).

## Snapshot the VM remotely

Once the VM is configured as needed, Eviden VM Agent can do a snapshot of the VM containing fingerprint of the executables and metadata related to TEE and TPM.

### Install the Eviden VM CLI on your local machine

Install the Eviden VM CLI on a local machine

=== "Ubuntu 22.04"

    Download the binary and allow it to be executed:

    ```console title="On the local machine"
    sudo apt update && sudo apt install -y wget
    wget https://package.cosmian.com/cosmian_vm/1.3.21/ubuntu-22.04/cosmian-vm_1.3.21-1_amd64.deb
    sudo apt install ./cosmian-vm_1.3.21-1_amd64.deb
    cosmian_vm --version
    ```

=== "Ubuntu 24.04"

    Download the binary and allow it to be executed:

    ```console title="On the local machine"
    sudo apt update && sudo apt install -y wget
    wget https://package.cosmian.com/cosmian_vm/1.3.21/ubuntu-24.04/cosmian-vm_1.3.21-1_amd64.deb
    sudo apt install ./cosmian-vm_1.3.21-1_amd64.deb
    cosmian_vm --version
    ```

=== "RHEL 9"

    Download the binary and allow it to be executed:

    ```console title="On the local machine"
    sudo dnf update && dnf install -y wget
    wget https://package.cosmian.com/cosmian_vm/1.3.21/rhel9/cosmian_vm-1.3.21-1.x86_64.rpm
    sudo dnf install ./cosmian_vm-1.3.21-1.x86_64.rpm
    cosmian_vm --version
    ```

=== "MacOS / Windows"

    Start a Ubuntu-based Docker container and enter it:

    ```console title="On the local machine"
    docker run -it ubuntu:22.04 /bin/bash
    ```

    Download the binary and allow it to be executed:

    ```console title="In Docker container (local machine)"
    apt update && apt install -y wget
    wget https://package.cosmian.com/cosmian_vm/1.3.21/ubuntu-22.04/cosmian-vm_1.3.21-1_amd64.deb
    apt install ./cosmian-vm_1.3.21-1_amd64.deb
    ```

Generate a snapshot of the Eviden VM:

```console title="On the local machine"
cosmian_vm --url https://${COSMIAN_VM_IP_ADDR}:5555 --allow-insecure-tls snapshot
```

## Verify the VM snapshot

Take a look at the [global flow](./index.md#verification-of-the-remote-instance) to fully understand the whole verification process of an Eviden VM.

Previous downloaded snapshot is stored as `cosmian_vm.snapshot` file (see the [previous step](#snapshot-the-vm-remotely)).

- At <u>anytime</u>, the Eviden VM integrity can be verified by running:

```console title="On the local machine"
cosmian_vm --url https://${COSMIAN_VM_IP_ADDR}:5555 --allow-insecure-tls \
          verify --snapshot cosmian_vm.snapshot
```

!!! info "Why `--allow-insecure-tls` flag?"

    When the agent starts (see step [Snapshot the VM](#snapshot-the-vm-remotely)) self-signed certificate is created to enable HTTPS out of the box.

    The self-signed certificate can be replaced by a certificate signed by a trusted authority such as **Let's Encrypt** (see [certbot](https://certbot.eff.org/) for certificate generation).

    See [how to setup trusted certificates](./advanced_settings.md#configure-https-with-your-own-domain).

## Deploy your application as a service

The benefit of setting the deployed app as a service is that Eviden VM Agent is able to:

- handle the lifetime cycle of the app (start, stop, restart)
- deploy safely (in encrypted folder) the config file

### Setup the systemd service

Connect to the Eviden VM instance through SSH to perform this setup.

1. write a service file (here compatible with `systemctl`)

    ```toml title="my_app.service"
    [Unit]
    Description=My App
    Requires=multi-user.target
    After=multi-user.target mount_luks.service cosmian_vm_agent.service

    [Service]
    Type=simple
    User=root
    ExecStart=/usr/local/bin/my_app
    Restart=on-failure
    RestartSec=3s
    Environment="MY_APP_CONF=/var/lib/cosmian_vm/data/app/app.conf"

    [Install]
    WantedBy=multi-user.target
    ```

    !!! info "About the paths..."

            Any provided config file will be renamed to `app.conf` and will be stored as filepath `/var/lib/cosmian_vm/data/app/app.conf`, so the app `my_app` may know the location of configuration file.

            Here the env variable `MY_APP_CONF` is used to forward this information to `my_app`.

2. register the new service to `systemctl`

Copy the `my_app.service` file into `/etc/systemd/system/my_app.service` and enable this service (without starting it, **Eviden VM Agent** that will be responsible of starting it)

```bash
sudo systemctl enable my_app
sudo systemctl daemon-reload
```

**Note**: `my_app` and `my_app_svc` are indicative naming and can be changed, but don't forget to update the Eviden VM Agent config file (`/etc/cosmian_vm/agent.toml`) as well.

### Configure the remote app safely

On the local machine, write the config file of the app, and then use the Eviden VM CLI to remotely configure the app.

1. write the app config file

   ```toml title="my_app.toml"
   [my_cfg]
   key = "value"
   secret = "a98jfdol"
   ```

   The format (TOML, JSON, INI...) of this config file depends on the app but the Eviden VM CLI doesn't care, as the config file is treated as a blob of bytes.

2. send the configuration using `cosmian_vm` CLI

   ```console
   cosmian_vm --url https://app.company.com app init -c my_app.toml
   ```

   The app conf is written in the encrypted folder.

   Eviden VM Agent start/restart automatically the app
   after writing the config file when `init` is called.

### Control the remote app as a service

The `cosmian_vm` CLI also contains two subcommands designed to drive your application running inside the _Eviden VM_.

It could be relevant if the personnel in charge of the application doesn't have the rights to connect to the _Eviden VM_ through SSH for instance.

!!! warning "Security"

    If your *Eviden VM* is reachable over Internet, be aware that anyone can control your application. Out of the box the access to the `cosmian_vm_agent` endpoints is not authenticated.

Before going any further, you need to add a paragraph `app` inside the _Eviden VM_ configuration file, as follow:

```toml
[agent]
host = "0.0.0.0"
port = 5555
ssl_certificate = "data/cosmianvm.cosmian.dev/cert.pem"
ssl_private_key = "data/cosmianvm.cosmian.dev/key.pem"
tpm_device = "/dev/tpmrm0"

[app]
service_type = "systemd"
service_name = "my_app"
app_storage = "data/app"
```

The `service_type` could be `standalone`, `systemd` or `supervisor` and defines the way to start/stop the application.
The `service_name` field defines the name of the service or the binary to start/stop.
The `app_storage` field defines the root path where the application will store its data. If it's a relative path, the root path will be located inside `/var/lib/cosmian_vm/`. If you put it in the subfolder `data`, this directory is therefore encrypted and protected from the cloud provider.

!!! warning "only `data/` is encrypted"

    Only the `data/app/` part is customizable in the Eviden VM Agent config file (`/etc/cosmian_vm/agent.toml`), but it remains relative to `/var/lib/cosmian_vm/`.

    Keep in mind that `/var/lib/cosmian_vm/data` is the mount point of the encrypted folder.
    Anything outside this folder is NOT encrypted!

Let's imagine, the application is installed in the _Eviden VM_ but not configured and started. Then, you can provide a configuration file (containing secrets for instance) and start it using:

```console
cosmian_vm --url https://app.company.com app init --conf app.json
```

Also, if needed, the application can be restarted using:

```console
cosmian_vm --url https://app.company.com app restart
```

The configuration file can be anything the application expects. Here, a json file. It will be sent to the `cosmian_vm_agent` and stored in the LUKS container in `/var/lib/cosmian_vm/data/app/app.conf`.

If you call again `init` the previous configuration file is overwritten.
