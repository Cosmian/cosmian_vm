# Fedora CoreOS on GCP

This guide explains how to run the Eviden VM Agent on [Fedora CoreOS](https://fedoraproject.org/coreos/) (FCOS) instead of the Ubuntu or RHEL images:

1. the basics of Fedora CoreOS,
2. how to compile the Butane configuration `resources/cosmian_vm.bu` into an Ignition configuration,
3. how to launch a Google Cloud Confidential VM with this Ignition configuration.

## Fedora CoreOS basics

Fedora CoreOS is a minimal, image-based Linux distribution designed to run containerized workloads. It differs from a classic distribution on a few key points.

### An immutable operating system

The operating system is shipped as a single image (an OSTree commit, also distributed as a container image) managed by `rpm-ostree`. There is no `dnf install` on a running FCOS node: the whole `/usr` is read-only and the OS is updated atomically, with rollback in case of failure.

| Path                       | Behaviour                                             |
| -------------------------- | ----------------------------------------------------- |
| `/usr`                     | read-only, part of the OS image                       |
| `/etc`                     | writable, local changes are merged on each OS update  |
| `/var`                     | writable, never touched by OS updates                 |
| `/usr/local`               | symbolic link to `/var/usrlocal` (writable)           |
| `/root`, `/home`, `/opt`   | symbolic links to `/var/roothome`, `/var/home`, `/var/opt` |

This is why the Eviden VM Agent RPM is not installed as a package on FCOS: it installs files into `/usr/local` and `/root`, which `rpm-ostree` refuses. Instead, the RPM is downloaded and extracted on first boot (see [below](#what-the-eviden-vm-configuration-does)).

### Provisioning with Ignition

FCOS does not use `cloud-init`. A node is configured by [Ignition](https://coreos.github.io/ignition/), which:

- runs **only once**, on the very first boot, from the initramfs, before the real root filesystem is used,
- reads a JSON configuration (the *Ignition config*) from the cloud provider: on GCP, the `user-data` instance metadata,
- partitions disks, writes files, creates users and SSH keys, and enables systemd units,
- fails the boot if anything goes wrong (a missing file, a bad checksum, an invalid config): a node is either fully provisioned or not booted at all.

Changing the Ignition config of an existing instance has no effect: create a new instance instead.

### Butane: the human-friendly format

Ignition configs are JSON and not meant to be written by hand. You write a [Butane](https://coreos.github.io/butane/) config in YAML instead (`.bu` file) and compile it into an Ignition config (`.ign` file). Butane also embeds local files into the Ignition config and validates the result.

### Other defaults worth knowing

- **Users**: the default user is `core`, with `sudo` rights and no password. Logging in requires an SSH key provided in the Ignition config.
- **Security**: SELinux is enforcing, no firewall is enabled.
- **Updates**: FCOS updates itself automatically with [Zincati](https://coreos.github.io/zincati/) and reboots to apply updates. The Eviden VM configuration disables Zincati since an OS update would change the measured files of the VM and break the verification against your snapshot.
- **Streams**: FCOS is released in three streams: `stable`, `testing` and `next`. Use `stable`.

## What the Eviden VM configuration does

The Butane config `resources/cosmian_vm.bu` is the FCOS equivalent of the Ansible playbooks used to build the Ubuntu and RHEL images. It:

- adds the IMA kernel arguments `ima_policy=tcb ima_hash=sha256 ima_template=ima-ng`,
- downloads the `cosmian_vm_agent` RPM and the `cosmiand` SELinux module from `package.cosmian.com`, both pinned by SHA-256,
- writes the agent configuration `/etc/cosmian_vm/agent.toml`, the LUKS mount script and the systemd units `mount_luks.service` and `cosmian_vm_agent.service` (copied from the [`pkg/`](https://github.com/Cosmian/cosmian_vm/tree/main/pkg) folder),
- writes the IMA policy (copied from the Ansible role `configure_ima`),
- mounts `/var/tmp` as a 1 GB `tmpfs` and disables automatic updates.

It does not provision any SSH key: by default, no one can log in to the VM.

The first boot sequence is:

1. Ignition provisions the node, then reboots once to apply the kernel arguments.
2. `cosmian_vm_setup.service` extracts the agent from the RPM, installs the SELinux module and the IMA policy, enables the agent services, and reboots.
3. On the next boot, IMA loads the custom policy, `cosmian_vm_agent` starts, creates its LUKS container and its TLS certificate, and listens on port `5555`.

Plan a few minutes between the instance creation and the availability of the agent.

## Compile the Butane config into an Ignition config

### Prerequisites

Install Butane, or use its container image with Podman or Docker:

=== "Container (any OS)"

    ```console title="On the local machine"
    podman pull quay.io/coreos/butane:release
    ```

=== "Fedora"

    ```console title="On the local machine"
    sudo dnf install -y butane
    ```

=== "Binary"

    Download the binary for your OS from the [Butane releases](https://github.com/coreos/butane/releases) page.

### Review the config before compiling

Edit `resources/cosmian_vm.bu` to check two points:

- **SSH key** (optional): to log in to the VM, add your public key, for instance the content of `~/.ssh/id_ed25519.pub`, after the `version` field:

    ```yaml
    passwd:
      users:
        - name: core
          ssh_authorized_keys:
            - ssh-ed25519 AAAA... user@host
    ```

- **Agent RPM**: the URL contains the version of the Eviden VM Agent and the `verification.hash` field contains the SHA-256 of the RPM. If you change the version, update the hash too:

    ```console title="On the local machine"
    curl -sSL https://package.cosmian.com/cosmian_vm/1.4.7/rhel10/cosmian_vm_agent-1.4.7-1.x86_64.rpm | sha256sum
    ```

!!! warning "Hash mismatch"
    Ignition verifies the SHA-256 of every downloaded file. If the RPM published on `package.cosmian.com` does not match the hash of the config, the first boot fails. Recompute the hash and compile the config again.

!!! warning "SSH key"
    The SSH key gives `root` access to the VM through `sudo`. Remove it for production deployments where no one should log in to the VM.

### Compile

The config embeds files from the repository (`pkg/agent.toml`, `pkg/mount_luks.sh`, `pkg/*.service` and the IMA policy of the Ansible role `configure_ima`), so run Butane **from the repository root** with `--files-dir .`:

=== "Container (any OS)"

    ```console title="On the local machine"
    cd cosmian_vm
    podman run --rm -v "$PWD":/src:ro,z -w /src quay.io/coreos/butane:release \
      --pretty --strict --files-dir . resources/cosmian_vm.bu > resources/cosmian_vm.ign
    ```

=== "Butane installed"

    ```console title="On the local machine"
    cd cosmian_vm
    butane --pretty --strict --files-dir . resources/cosmian_vm.bu > resources/cosmian_vm.ign
    ```

The options are:

| Option            | Effect                                                                 |
| ----------------- | ---------------------------------------------------------------------- |
| `--files-dir .`   | directory from which the `local:` and `contents_local:` files are read |
| `--strict`        | fails on warnings, not only on errors                                  |
| `--pretty`        | indents the JSON output                                                |

The result `resources/cosmian_vm.ign` is the Ignition config to provide to the instance. The files of the repository are copied into it: compile again after any change of `resources/cosmian_vm.bu` or of the embedded files.

## Launch a Google Cloud instance

### Prerequisites

- The [Google Cloud CLI](https://cloud.google.com/sdk/docs/install) installed and authenticated (`gcloud auth login`).
- A project in which you can create instances and firewall rules.
- The Ignition config `resources/cosmian_vm.ign` compiled as above.

FCOS publishes its GCP images in the public project `fedora-coreos-cloud`, with one image family per stream (`fedora-coreos-stable`, `fedora-coreos-testing`, `fedora-coreos-next`). These images support AMD SEV, AMD SEV-SNP and Intel TDX Confidential VMs.

### Choose the confidential technology

| Technology  | `--confidential-compute-type` | Machine type (example) | Extra options                 | Zone (example)   |
| ----------- | ----------------------------- | ---------------------- | ----------------------------- | ---------------- |
| AMD SEV-SNP | `SEV_SNP`                     | `n2d-standard-2`       | `--min-cpu-platform="AMD Milan"` | `europe-west4-a` |
| Intel TDX   | `TDX`                         | `c3-standard-4`        |                               | `us-central1-a`  |

Check the [Confidential VM documentation](https://cloud.google.com/confidential-computing/confidential-vm/docs/supported-configurations) for the machine types and zones available for each technology.

### Create the instance

The Ignition config is passed in the `user-data` metadata key:

=== "AMD SEV-SNP"

    ```console title="On the local machine"
    PROJECT=my-gcp-project
    ZONE=europe-west4-a
    NAME=eviden-vm-fcos

    gcloud compute instances create "$NAME" \
      --project "$PROJECT" \
      --zone "$ZONE" \
      --machine-type n2d-standard-2 \
      --min-cpu-platform="AMD Milan" \
      --confidential-compute-type=SEV_SNP \
      --maintenance-policy=TERMINATE \
      --shielded-vtpm \
      --shielded-integrity-monitoring \
      --image-project fedora-coreos-cloud \
      --image-family fedora-coreos-stable \
      --boot-disk-size 20GB \
      --tags "$NAME" \
      --metadata-from-file user-data=resources/cosmian_vm.ign
    ```

=== "Intel TDX"

    ```console title="On the local machine"
    PROJECT=my-gcp-project
    ZONE=us-central1-a
    NAME=eviden-vm-fcos

    gcloud compute instances create "$NAME" \
      --project "$PROJECT" \
      --zone "$ZONE" \
      --machine-type c3-standard-4 \
      --confidential-compute-type=TDX \
      --maintenance-policy=TERMINATE \
      --shielded-vtpm \
      --shielded-integrity-monitoring \
      --image-project fedora-coreos-cloud \
      --image-family fedora-coreos-stable \
      --boot-disk-size 20GB \
      --tags "$NAME" \
      --metadata-from-file user-data=resources/cosmian_vm.ign
    ```

The vTPM (`--shielded-vtpm`) is required: the agent uses it to seal the LUKS container key and to sign the attestation quotes.

!!! info "The Ignition config is not secret"
    Anyone allowed to read the instance metadata in your project, and any process running on the VM, can read the `user-data` key. Do not put secrets in the Butane config.

### Open the ports

Allow SSH (`22`) and the Eviden VM Agent (`5555`), preferably from your IP address only:

```console title="On the local machine"
gcloud compute firewall-rules create "$NAME" \
  --project "$PROJECT" \
  --network default \
  --allow tcp:22,tcp:5555 \
  --source-ranges "$(curl -s https://ifconfig.me)/32" \
  --target-tags "$NAME"
```

### Follow the first boot

Ignition and the setup service log to the serial console:

```console title="On the local machine"
gcloud compute instances get-serial-port-output "$NAME" --project "$PROJECT" --zone "$ZONE"
```

Get the public IP address of the instance and, if you added an SSH key to the Butane config, log in:

```console title="On the local machine"
IP_ADDR=$(gcloud compute instances describe "$NAME" --project "$PROJECT" --zone "$ZONE" \
  --format='get(networkInterfaces[0].accessConfigs[0].natIP)')
ssh -i ~/.ssh/id_ed25519 core@"$IP_ADDR"
```

Check that the setup is completed and that the agent is running:

```console title="On the Eviden VM"
systemctl status cosmian_vm_setup.service mount_luks.service cosmian_vm_agent.service
cat /proc/cmdline                          # contains ima_policy=tcb ima_hash=sha256 ima_template=ima-ng
sudo cat /sys/kernel/security/ima/policy   # contains the cosmiand_* rules
```

`cosmian_vm_setup.service` is reported as skipped (`ConditionPathExists=!/var/lib/cosmian_vm/.setup_done was not met`) once the setup is done: this is expected.

### Snapshot and verify the VM

The agent is now reachable on `https://$IP_ADDR:5555`. Snapshot and verify the VM with the Eviden VM CLI as for the other images (see [Verify the VM snapshot](deployment_guide.md#verify-the-vm-snapshot)):

```console title="On the local machine"
cosmian_vm --url https://"$IP_ADDR":5555 --allow-insecure-tls snapshot
cosmian_vm --url https://"$IP_ADDR":5555 --allow-insecure-tls verify --snapshot cosmian_vm.snapshot
```

### Verify the kernel and the initramfs (PCR-9)

GRUB measures the kernel and the initramfs into the PCR-9 of the vTPM. Their digests do not depend on the VM: compute them from the Fedora CoreOS image booted by the VM. Get its digest on the VM:

```console title="On the Eviden VM"
rpm-ostree status    # the "Digest: sha256:..." line of the booted deployment
```

Then compute the digests of the kernel and the initramfs on your machine:

```console title="On the local machine"
podman run --rm quay.io/fedora/fedora-coreos@sha256:<digest> \
  sh -c 'sha256sum /usr/lib/modules/*/vmlinuz /usr/lib/modules/*/initramfs.img'
```

And require them when verifying the VM:

```console title="On the local machine"
cosmian_vm --url https://"$IP_ADDR":5555 --allow-insecure-tls verify --snapshot cosmian_vm.snapshot \
  --pcr9 --kernel-digest <sha256 of vmlinuz> --initramfs-digest <sha256 of initramfs.img>
```

!!! info "The Ignition config is not covered by PCR-9"
    Ignition reads its config from the GCP metadata, not from a file read by GRUB. To cover the Ignition config by the PCR-9, embed it in the initramfs of a custom Fedora CoreOS image (`/usr/lib/ignition/user.ign`) and require the digest of this initramfs.

### Delete the instance

```console title="On the local machine"
gcloud compute instances delete "$NAME" --project "$PROJECT" --zone "$ZONE"
gcloud compute firewall-rules delete "$NAME" --project "$PROJECT"
```

## Troubleshooting

| Symptom                                                    | Cause and solution                                                                                                                                                       |
| ---------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| The serial console shows `Ignition failed` and an emergency shell | Read the error above it. A `hash mismatch` means the RPM published on `package.cosmian.com` changed: update `verification.hash` in the Butane config, compile again and recreate the instance. |
| SSH refuses the key                                        | The key is not in the Butane config, or the instance was created with another Ignition config. Changing `user-data` afterwards has no effect: recreate the instance.        |
| `cosmian_vm_agent` is not running                          | Check `journalctl -b -1 -u cosmian_vm_setup` (setup logs of the previous boot) and `journalctl -u cosmian_vm_agent`.                                                     |
| Port `5555` is unreachable                                 | Check the firewall rule and its `--target-tags`, and that the instance has the same network tag.                                                                          |
