use anyhow::Result;
use clap::Args;
use cosmian_vm_client::{
    client::CosmianVmClient,
    cloud_provider::CloudProvider,
    snapshot::{CosmianVmSnapshot, SnapshotFiles},
};
use ima::{
    event_log::{EventLog, BOOT_LOADER_PCR_ID},
    ima::Ima,
};
use rand::RngCore;
use sha2::Digest;
use std::{collections::HashSet, fs, path::PathBuf};
use tee_attestation::{
    az_verify_quote as az_tee_verify_quote, forge_report_data_with_nonce,
    verify_quote as tee_verify_quote,
};
use tls_cert::get_tls_certificate_from_url;
use tokio::task::spawn_blocking;
use tpm_quote::{get_pcr_digest_from_quote, verify_quote as tpm_verify_quote, PcrHashMethod};

/// Verify a Cosmian VM
#[derive(Args, Debug)]
pub struct VerifyArgs {
    /// Path of the Cosmian VM snapshot
    #[arg(short, long)]
    snapshot: PathBuf,

    /// Path of the whitelist to avoid integrity check when verifying files
    #[arg(short, long)]
    whitelist: Option<PathBuf>,

    /// Application urls (`domain_name:port`) to verify against Cosmian VM TLS certificate
    #[arg(short, long)]
    application: Option<Vec<String>>,

    /// Also verify the PCR-9, extended by the boot loader with the digests of the files it reads
    /// (GRUB configuration, kernel, initramfs): the PCR-9 is recomputed from the TCG event log,
    /// checked against the TPM quote and its events are compared to the snapshot
    #[arg(long)]
    pcr9: bool,

    /// Expected digest (hex) of the kernel loaded by the boot loader, in the hash algorithm of
    /// the TPM quote (SHA-256)
    #[arg(long, requires = "pcr9")]
    kernel_digest: Option<String>,

    /// Expected digest (hex) of the initramfs loaded by the boot loader, in the hash algorithm
    /// of the TPM quote (SHA-256)
    #[arg(long, requires = "pcr9")]
    initramfs_digest: Option<String>,
}

impl VerifyArgs {
    pub async fn run(&self, client: &CosmianVmClient) -> Result<()> {
        println!("Reading the snapshot...");

        let snapshot = fs::read_to_string(&self.snapshot)?;
        let snapshot: CosmianVmSnapshot = serde_json::from_str(&snapshot)?;

        let kernel_digest = self.kernel_digest.as_deref().map(hex::decode).transpose()?;
        let initramfs_digest = self
            .initramfs_digest
            .as_deref()
            .map(hex::decode)
            .transpose()?;

        let whitelist = if let Some(whitelist) = &self.whitelist {
            let content = fs::read_to_string(whitelist)?;

            Some(&HashSet::from_iter(content.split('\n').filter_map(
                |line| {
                    if let Some((path, digest)) = line.split_once(' ') {
                        if let Ok(dgst) = hex::decode(digest) {
                            return Some((path.to_string(), dgst));
                        }
                    }
                    None
                },
            )))
        } else {
            None
        };

        println!(
            "Fetching the collaterals... (cloud_type: {:?})",
            snapshot.cloud_type
        );

        let mut nonce: [u8; 32] = [0u8; 32];

        if let Some(cloud_type) = snapshot.cloud_type {
            if cloud_type != CloudProvider::Azure && cloud_type != CloudProvider::AWS {
                // Random nonce for all cloud provider except Microsoft Azure
                // because REPORT_DATA can't be set in quote
                rand::thread_rng().fill_bytes(&mut nonce);
            }
        }

        let quote = client.tee_quote(&nonce).await?;

        match snapshot.filehashes {
            None if self.pcr9 => {
                anyhow::bail!("The PCR-9 verification requires a TPM but the snapshot has no TPM measurements");
            }
            None => {
                println!("[ WARNING ] No files hash in the snapshot");
                println!("[ SKIP ] Verifying VM integrity");
                println!("[ SKIP ] Verifying TPM attestation");
            }
            Some(filehashes) => {
                // The boot loader measurements are only logged at boot time: fetch them once
                let event_log = if self.pcr9 {
                    let event_log = client.tpm_event_log().await.map_err(|e| {
                        anyhow::anyhow!("Can't get the TCG event log, the Cosmian VM Agent may be too old to verify the PCR-9: {e}")
                    })?;
                    Some(EventLog::try_from(event_log.as_slice())?)
                } else {
                    None
                };
                let extra_pcrs = if self.pcr9 {
                    vec![BOOT_LOADER_PCR_ID as u8]
                } else {
                    vec![]
                };

                let mut ima_binary = client.ima_binary().await?;
                let mut ima_entries = ima::ima::Ima::try_from(&ima_binary[..])?;

                let mut tpm_quote_response = client.tpm_quote(&nonce, &extra_pcrs).await?;
                let mut quote_pcrs_digest = get_pcr_digest_from_quote(&tpm_quote_response.quote)?;

                tracing::debug!(
                    "Cosmian VM CLI: verify: tpm_quote_response: {tpm_quote_response:?}"
                );

                if self.pcr9
                    && !tpm_quote_response
                        .pcr_list
                        .contains(&(BOOT_LOADER_PCR_ID as u8))
                {
                    anyhow::bail!("The Cosmian VM Agent did not quote the PCR-9: upgrade the Cosmian VM Agent");
                }

                let mut pcrs_value = quoted_pcrs_value(
                    &ima_entries,
                    event_log.as_ref(),
                    &tpm_quote_response.pcr_value_hash_method,
                )?;

                // Try to fetch IMA at most 3 times if PCRs digest doesn't match
                for i in 0..3 {
                    let pcrs_digest = sha2::Sha256::digest(&pcrs_value).to_vec();

                    if pcrs_digest == quote_pcrs_digest {
                        break;
                    }

                    tracing::debug!(
                        "[{}] PCRs digest from IMA and event log: {:?}\nPCRs digest signed by TPM: {:?}, PCR",
                        i + 1,
                        pcrs_digest,
                        quote_pcrs_digest
                    );

                    tpm_quote_response = client.tpm_quote(&nonce, &extra_pcrs).await?;
                    quote_pcrs_digest = get_pcr_digest_from_quote(&tpm_quote_response.quote)?;
                    ima_binary = client.ima_binary().await?;
                    ima_entries = ima::ima::Ima::try_from(&ima_binary[..])?;
                    pcrs_value = quoted_pcrs_value(
                        &ima_entries,
                        event_log.as_ref(),
                        &tpm_quote_response.pcr_value_hash_method,
                    )?;
                }

                if ima_binary.is_empty() {
                    anyhow::bail!("No IMA list recovered");
                }

                let failures = ima_entries.compare(&filehashes.0, whitelist);
                if !failures.entries.is_empty() {
                    failures.entries.iter().for_each(|entry| {
                        println!(
                            "Entry ({},{}) can't be found in the snapshot!",
                            entry.filename_hint,
                            hex::encode(&entry.filedata_hash)
                        );
                    });
                    println!("[ FAIL ] Verifying VM integrity");
                    anyhow::bail!("Unexpected binaries found!");
                } else {
                    println!(
                        "[ OK ] Verifying VM integrity (against {} files)",
                        filehashes.0.len()
                    );
                }

                tpm_verify_quote(
                    &tpm_quote_response.quote,
                    &tpm_quote_response.signature,
                    &tpm_quote_response.public_key,
                    Some(&nonce),
                    &pcrs_value,
                    &snapshot
                        .tpm_policy
                        .ok_or_else(|| anyhow::anyhow!("TPM policy is missing in the snapshot"))?,
                )?;

                println!("[ OK ] Verifying TPM attestation");

                if let Some(event_log) = &event_log {
                    verify_pcr9(
                        event_log,
                        &tpm_quote_response.pcr_value_hash_method,
                        snapshot.pcr9_events.as_ref(),
                        kernel_digest.as_deref(),
                        initramfs_digest.as_deref(),
                    )?;
                }
            }
        };

        let mut policy = snapshot.tee_policy;

        match snapshot.cloud_type {
            Some(CloudProvider::GCP | CloudProvider::AWS) | None => {
                policy.set_report_data(&forge_report_data_with_nonce(
                    &nonce,
                    client.certificate.as_ref(),
                )?)?;
                spawn_blocking(move || tee_verify_quote(&quote, Some(&policy))).await??;
            }
            Some(CloudProvider::Azure) => {
                spawn_blocking(move || az_tee_verify_quote(&quote, &policy)).await??;
            }
        }

        println!("[ OK ] Verifying TEE attestation");

        if let Some(application_urls) = &self.application {
            for application_url in application_urls {
                let mut application_url = application_url.clone();
                if !application_url.starts_with("http://")
                    && !application_url.starts_with("https://")
                {
                    application_url.insert_str(0, "https://");
                }

                let app_certificate =
                    get_tls_certificate_from_url(&application_url).map_err(|e| {
                        anyhow::anyhow!(format!(
                            "Can't get the application certificate for {application_url}: {e}"
                        ))
                    })?;

                if app_certificate != client.certificate.as_ref() {
                    println!("[ FAIL ] TLS certificate for application {application_url} differs from Cosmian VM Agent TLS certificate");
                } else {
                    println!("[ OK ] Verifying TLS application for {application_url}");
                }
            }
        }

        Ok(())
    }
}

/// Concatenate the values of the quoted PCRs in ascending order, as hashed by the TPM in the quote:
/// the IMA PCR recomputed from the IMA list and, if any, the PCR-9 recomputed from the event log
fn quoted_pcrs_value(
    ima: &Ima,
    event_log: Option<&EventLog>,
    hash_method: &PcrHashMethod,
) -> Result<Vec<u8>> {
    let mut pcrs = vec![(ima.pcr_id(), ima.pcr_value(hash_method.clone())?)];
    if let Some(event_log) = event_log {
        pcrs.push((
            BOOT_LOADER_PCR_ID,
            event_log.pcr_value(BOOT_LOADER_PCR_ID, hash_method)?,
        ));
    }
    pcrs.sort_by_key(|(pcr_id, _)| *pcr_id);

    Ok(pcrs.into_iter().flat_map(|(_, value)| value).collect())
}

/// Verify the events extended into PCR-9 by the boot loader (the PCR-9 value is already verified
/// against the TPM quote): all of them must be in the snapshot, and the kernel and the initramfs
/// must have the expected digests
fn verify_pcr9(
    event_log: &EventLog,
    hash_method: &PcrHashMethod,
    snapshot_events: Option<&SnapshotFiles>,
    kernel_digest: Option<&[u8]>,
    initramfs_digest: Option<&[u8]>,
) -> Result<()> {
    let snapshot_events = snapshot_events.ok_or_else(|| {
        anyhow::anyhow!("PCR-9 events are missing in the snapshot: take a new snapshot")
    })?;
    let events = event_log.pcr_events(BOOT_LOADER_PCR_ID, hash_method)?;

    let unknown_events = events
        .iter()
        .filter(|event| !snapshot_events.0.contains(*event))
        .collect::<Vec<_>>();
    if !unknown_events.is_empty() {
        unknown_events.iter().for_each(|(description, digest)| {
            println!(
                "PCR-9 event ({description},{}) can't be found in the snapshot!",
                hex::encode(digest)
            );
        });
        println!("[ FAIL ] Verifying PCR-9");
        anyhow::bail!("Unexpected files loaded by the boot loader!");
    }

    for (kind, file_name_prefixes, expected_digest) in [
        ("kernel", &["vmlinuz"][..], kernel_digest),
        ("initramfs", &["initramfs", "initrd"][..], initramfs_digest),
    ] {
        let Some(expected_digest) = expected_digest else {
            continue;
        };

        let loaded_files = events
            .iter()
            .filter(|(description, _)| {
                description.rsplit('/').next().is_some_and(|file_name| {
                    file_name_prefixes
                        .iter()
                        .any(|prefix| file_name.starts_with(prefix))
                })
            })
            .collect::<Vec<_>>();
        if loaded_files.is_empty() {
            println!("[ FAIL ] Verifying PCR-9");
            anyhow::bail!("No {kind} found in the PCR-9 events");
        }

        for (description, digest) in loaded_files {
            if digest != expected_digest {
                println!(
                    "PCR-9 event ({description},{}) is not the expected {kind} ({})",
                    hex::encode(digest),
                    hex::encode(expected_digest)
                );
                println!("[ FAIL ] Verifying PCR-9");
                anyhow::bail!("Unexpected {kind} loaded by the boot loader!");
            }
        }
    }

    println!(
        "[ OK ] Verifying PCR-9 (against {} events, recomputed PCR-9: {})",
        events.len(),
        hex::encode(event_log.pcr_value(BOOT_LOADER_PCR_ID, hash_method)?)
    );

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Event log of Fedora CoreOS 45.20261118.3.1 booted by OVMF with a swtpm TPM
    const FCOS_EVENT_LOG: &[u8] = include_bytes!("../../ima/data/event_log_fcos.bin");
    const FCOS_KERNEL_DIGEST: &str =
        "c0d49448e85a403b1763967a186e54ccc91dc9cda1e04efb9dcbb9a14dce251f";
    const FCOS_INITRAMFS_DIGEST: &str =
        "9a012fdc0adf1eb31794d75250da78e3b150023e360d30d6b45ae81070f53ec1";

    fn fcos_snapshot_events(event_log: &EventLog) -> SnapshotFiles {
        SnapshotFiles(
            event_log
                .pcr_events(BOOT_LOADER_PCR_ID, &PcrHashMethod::Sha256)
                .unwrap()
                .into_iter()
                .collect(),
        )
    }

    #[test]
    fn test_quoted_pcrs_value() {
        let event_log = EventLog::try_from(FCOS_EVENT_LOG).unwrap();
        let ima = Ima::try_from(include_bytes!("../../ima/data/ima.bin").as_slice()).unwrap();

        let pcr9 = event_log
            .pcr_value(BOOT_LOADER_PCR_ID, &PcrHashMethod::Sha256)
            .unwrap();
        let pcr10 = ima.pcr_value(PcrHashMethod::Sha256).unwrap();

        assert_eq!(
            quoted_pcrs_value(&ima, None, &PcrHashMethod::Sha256).unwrap(),
            pcr10
        );
        // The TPM hashes the PCRs in ascending order
        assert_eq!(
            quoted_pcrs_value(&ima, Some(&event_log), &PcrHashMethod::Sha256).unwrap(),
            [pcr9, pcr10].concat()
        );
    }

    #[test]
    fn test_verify_pcr9() {
        let event_log = EventLog::try_from(FCOS_EVENT_LOG).unwrap();
        let snapshot_events = fcos_snapshot_events(&event_log);
        let kernel_digest = hex::decode(FCOS_KERNEL_DIGEST).unwrap();
        let initramfs_digest = hex::decode(FCOS_INITRAMFS_DIGEST).unwrap();

        verify_pcr9(
            &event_log,
            &PcrHashMethod::Sha256,
            Some(&snapshot_events),
            Some(&kernel_digest),
            Some(&initramfs_digest),
        )
        .unwrap();

        // Snapshot taken by an agent without PCR-9 support
        assert!(verify_pcr9(&event_log, &PcrHashMethod::Sha256, None, None, None).is_err());

        // A file loaded by the boot loader is not in the snapshot
        let mut missing_event = snapshot_events.clone();
        let grub_cfg = missing_event
            .0
            .iter()
            .find(|(description, _)| description.ends_with("/grub2/grub.cfg"))
            .cloned()
            .unwrap();
        missing_event.0.remove(&grub_cfg);
        assert!(verify_pcr9(
            &event_log,
            &PcrHashMethod::Sha256,
            Some(&missing_event),
            None,
            None
        )
        .is_err());

        // Unexpected kernel or initramfs
        assert!(verify_pcr9(
            &event_log,
            &PcrHashMethod::Sha256,
            Some(&snapshot_events),
            Some(&initramfs_digest),
            None
        )
        .is_err());
        assert!(verify_pcr9(
            &event_log,
            &PcrHashMethod::Sha256,
            Some(&snapshot_events),
            None,
            Some(&kernel_digest)
        )
        .is_err());
    }
}
