//! Parser of the TCG event log written by the UEFI firmware and the boot loader.
//!
//! Format: TCG PC Client Platform Firmware Profile Specification, section 10.
//! The first event always uses the legacy SHA-1 format. If it is a `Spec ID Event03`,
//! the following events use the crypto agile format (one digest per PCR bank),
//! otherwise all the events use the SHA-1 format.

use std::fs;

use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};
use tpm_quote::PcrHashMethod;

use crate::error::Error;

const EVENT_LOG_PATH: &str = "/sys/kernel/security/tpm0/binary_bios_measurements";

/// PCR extended by the boot loader (GRUB) with the digest of the files it reads:
/// its configuration, the kernel and the initramfs
pub const BOOT_LOADER_PCR_ID: u32 = 9;

/// Event logged but not extended into any PCR
const EV_NO_ACTION: u32 = 0x3;
const SPEC_ID_EVENT03_SIGNATURE: &[u8] = b"Spec ID Event03\0";
const STARTUP_LOCALITY_SIGNATURE: &[u8] = b"StartupLocality\0";

// TPM 2.0 algorithm identifiers (TPM 2.0 Library Specification, Part 2, Table 9)
const TPM_ALG_SHA1: u16 = 0x0004;
const TPM_ALG_SHA256: u16 = 0x000B;
const TPM_ALG_SHA384: u16 = 0x000C;
const TPM_ALG_SHA512: u16 = 0x000D;

/// Read the binary TCG event log
pub fn read_event_log() -> Result<Vec<u8>, Error> {
    Ok(fs::read(EVENT_LOG_PATH)?)
}

const fn algorithm_id(hash_method: &PcrHashMethod) -> u16 {
    match hash_method {
        PcrHashMethod::Sha1 => TPM_ALG_SHA1,
        PcrHashMethod::Sha256 => TPM_ALG_SHA256,
        PcrHashMethod::Sha384 => TPM_ALG_SHA384,
        PcrHashMethod::Sha512 => TPM_ALG_SHA512,
    }
}

/// Compute `hash(pcr_value || digest)` as the TPM does when extending a PCR
fn extend(hash_method: &PcrHashMethod, pcr_value: &[u8], digest: &[u8]) -> Vec<u8> {
    fn extend_with<D: Digest>(pcr_value: &[u8], digest: &[u8]) -> Vec<u8> {
        let mut hasher = D::new();
        hasher.update(pcr_value);
        hasher.update(digest);
        hasher.finalize().to_vec()
    }

    match hash_method {
        PcrHashMethod::Sha1 => extend_with::<Sha1>(pcr_value, digest),
        PcrHashMethod::Sha256 => extend_with::<Sha256>(pcr_value, digest),
        PcrHashMethod::Sha384 => extend_with::<Sha384>(pcr_value, digest),
        PcrHashMethod::Sha512 => extend_with::<Sha512>(pcr_value, digest),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub pcr: u32,
    pub event_type: u32,
    /// The digests of the event, one per PCR bank: (TPM algorithm identifier, digest)
    pub digests: Vec<(u16, Vec<u8>)>,
    pub data: Vec<u8>,
}

impl Event {
    /// Return the digest of the event for the PCR bank of `hash_method`
    #[must_use]
    pub fn digest(&self, hash_method: &PcrHashMethod) -> Option<&[u8]> {
        let algorithm_id = algorithm_id(hash_method);
        self.digests
            .iter()
            .find(|(id, _)| *id == algorithm_id)
            .map(|(_, digest)| digest.as_slice())
    }

    /// Return the event data as a string if it is printable (such as the paths of
    /// the files read by GRUB), its hex encoding otherwise
    #[must_use]
    pub fn description(&self) -> String {
        let data = self.data.strip_suffix(b"\0").unwrap_or(&self.data);
        match std::str::from_utf8(data) {
            Ok(description)
                if !description.is_empty() && !description.chars().any(char::is_control) =>
            {
                description.to_owned()
            }
            _ => hex::encode(&self.data),
        }
    }
}

#[derive(Debug, Clone)]
pub struct EventLog {
    pub events: Vec<Event>,
}

struct Reader<'a> {
    buffer: &'a [u8],
    offset: usize,
}

impl<'a> Reader<'a> {
    const fn new(buffer: &'a [u8]) -> Self {
        Self { buffer, offset: 0 }
    }

    const fn is_empty(&self) -> bool {
        self.offset >= self.buffer.len()
    }

    fn take(&mut self, size: usize) -> Result<&'a [u8], Error> {
        let end = self
            .offset
            .checked_add(size)
            .filter(|end| *end <= self.buffer.len())
            .ok_or_else(|| {
                Error::Parsing(format!("Event log truncated at offset {}", self.offset))
            })?;
        let bytes = &self.buffer[self.offset..end];
        self.offset = end;
        Ok(bytes)
    }

    fn u16(&mut self) -> Result<u16, Error> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, Error> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn sized_data(&mut self) -> Result<Vec<u8>, Error> {
        let size = self.u32()? as usize;
        Ok(self.take(size)?.to_vec())
    }

    /// Read an event in the legacy SHA-1 format (`TCG_PCClientPCREvent`)
    fn sha1_event(&mut self) -> Result<Event, Error> {
        let pcr = self.u32()?;
        let event_type = self.u32()?;
        let digest = self.take(20)?.to_vec();
        Ok(Event {
            pcr,
            event_type,
            digests: vec![(TPM_ALG_SHA1, digest)],
            data: self.sized_data()?,
        })
    }

    /// Read an event in the crypto agile format (`TCG_PCR_EVENT2`)
    fn crypto_agile_event(&mut self, digest_sizes: &[(u16, u16)]) -> Result<Event, Error> {
        let pcr = self.u32()?;
        let event_type = self.u32()?;
        let digest_count = self.u32()?;
        let mut digests = Vec::new();
        for _ in 0..digest_count {
            let algorithm_id = self.u16()?;
            let (_, digest_size) = digest_sizes
                .iter()
                .find(|(id, _)| *id == algorithm_id)
                .ok_or_else(|| {
                    Error::Parsing(format!(
                        "Event log: unknown hash algorithm {algorithm_id:#06x} at offset {}",
                        self.offset
                    ))
                })?;
            digests.push((algorithm_id, self.take(usize::from(*digest_size))?.to_vec()));
        }
        Ok(Event {
            pcr,
            event_type,
            digests,
            data: self.sized_data()?,
        })
    }
}

/// Return the (algorithm identifier, digest size) of the PCR banks listed in a `Spec ID Event03`
fn parse_spec_id_event(data: &[u8]) -> Result<Vec<(u16, u16)>, Error> {
    let mut reader = Reader::new(data);
    // signature, platformClass, specVersionMinor, specVersionMajor, specErrata, uintnSize
    reader.take(SPEC_ID_EVENT03_SIGNATURE.len() + 4 + 4)?;
    let algorithm_count = reader.u32()?;
    (0..algorithm_count)
        .map(|_| Ok((reader.u16()?, reader.u16()?)))
        .collect()
}

impl TryFrom<&[u8]> for EventLog {
    type Error = Error;

    fn try_from(event_log: &[u8]) -> Result<Self, Error> {
        let mut reader = Reader::new(event_log);

        let first_event = reader.sha1_event()?;
        let digest_sizes = if first_event.event_type == EV_NO_ACTION
            && first_event.data.starts_with(SPEC_ID_EVENT03_SIGNATURE)
        {
            Some(parse_spec_id_event(&first_event.data)?)
        } else {
            None
        };

        let mut events = vec![first_event];
        while !reader.is_empty() {
            events.push(match &digest_sizes {
                Some(digest_sizes) => reader.crypto_agile_event(digest_sizes)?,
                None => reader.sha1_event()?,
            });
        }

        Ok(Self { events })
    }
}

impl EventLog {
    /// Recompute the value of the PCR `pcr_id` by replaying the events of the log
    pub fn pcr_value(&self, pcr_id: u32, hash_method: &PcrHashMethod) -> Result<Vec<u8>, Error> {
        let mut pcr_value = vec![0u8; hash_method.size()];

        for event in self.events.iter().filter(|event| event.pcr == pcr_id) {
            if event.event_type == EV_NO_ACTION {
                // The locality from which the TPM has been started is the initial value of PCR 0
                if let Some(locality) = event
                    .data
                    .strip_prefix(STARTUP_LOCALITY_SIGNATURE)
                    .and_then(<[u8]>::first)
                {
                    if let Some(last_byte) = pcr_value.last_mut() {
                        *last_byte = *locality;
                    }
                }
                continue;
            }

            let digest = event.digest(hash_method).ok_or_else(|| {
                Error::Parsing(format!(
                    "Event log: no {hash_method:?} digest for an event of PCR {pcr_id}"
                ))
            })?;
            pcr_value = extend(hash_method, &pcr_value, digest);
        }

        Ok(pcr_value)
    }

    /// Return the (description, digest) of the events extended into the PCR `pcr_id`
    pub fn pcr_events(
        &self,
        pcr_id: u32,
        hash_method: &PcrHashMethod,
    ) -> Result<Vec<(String, Vec<u8>)>, Error> {
        self.events
            .iter()
            .filter(|event| event.pcr == pcr_id && event.event_type != EV_NO_ACTION)
            .map(|event| {
                let digest = event.digest(hash_method).ok_or_else(|| {
                    Error::Parsing(format!(
                        "Event log: no {hash_method:?} digest for an event of PCR {pcr_id}"
                    ))
                })?;
                Ok((event.description(), digest.to_vec()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Event log of Fedora CoreOS 45.20261118.3.1 booted by OVMF with a swtpm TPM
    const FCOS_EVENT_LOG: &[u8] = include_bytes!("../data/event_log_fcos.bin");

    #[test]
    fn test_replay_pcrs() {
        let event_log = EventLog::try_from(FCOS_EVENT_LOG).expect("Can't parse the event log");

        // Values read with `tpm2_pcrread` on the machine which wrote the event log
        let expected_sha1 = [
            "CB0D760E726B762161C7DB03C931CDE9CFF792F2",
            "E0416449E939712CE02A2A7E0DD0C0444B85C6D1",
            "3FC8BB293BD781F217222547B0888454F03C61CD",
            "B2A83B0EBF2F8374299A5B2BDFC31EA955AD7236",
            "27E8B48397872D7D22D45618755D6CC8E915BDF3",
            "9B597B15CDD4359839A9081ECBF0A3203C05D127",
            "B2A83B0EBF2F8374299A5B2BDFC31EA955AD7236",
            "1DBFFD353397AFBE91B5F90BFC53AF84D3E6B234",
            "D0A543FBF5E261D8747559D7CC31A7FDC7E66269",
            "B04C93D251CF8D8FB6E53A35E64E501122B61DEA",
        ];
        let expected_sha256 = [
            "A6BD49C03F0147EC19C636799CC7A94D13CFD84ACC3173B3A01D6A53A6B3D81D",
            "98F5F41121278B742B049C8E0120471C8E660C4BE8162360627B84E0E0D87D33",
            "0C086A8BA21BF3CBEEE845770A92C2131A00E79A981B035CB65407E97F5A870C",
            "3D458CFE55CC03EA1F443F1562BEEC8DF51C75E14A9FCF9A7234A13F198E7969",
            "BEA545EB53F1657C4274FA7E511EA90E5E852C903BDE5079A5A6F82596FDC4BF",
            "4B59C64E4D486D6025EA14FBF51D6244F8AC0BE4B57C52C32584BCA58E207444",
            "3D458CFE55CC03EA1F443F1562BEEC8DF51C75E14A9FCF9A7234A13F198E7969",
            "127C18EBA2300E30767FAFE71F4E5975776F665D22C7CA9017C7C24846B96FA1",
            "A80822E94078AD95846911880D1109F0F79085CA2A1ECC4DA3BB6310957F98EF",
            "12C788EB3C5D99F1EE50FF251777D8D0D4E3D10EFC4A7CA7031616EF21FE1E85",
        ];

        for (pcr_id, (sha1, sha256)) in (0u32..).zip(expected_sha1.iter().zip(expected_sha256)) {
            assert_eq!(
                event_log
                    .pcr_value(pcr_id, &PcrHashMethod::Sha1)
                    .expect("Can't replay the PCR"),
                hex::decode(sha1).unwrap(),
                "SHA-1 PCR {pcr_id}"
            );
            assert_eq!(
                event_log
                    .pcr_value(pcr_id, &PcrHashMethod::Sha256)
                    .expect("Can't replay the PCR"),
                hex::decode(sha256).unwrap(),
                "SHA-256 PCR {pcr_id}"
            );
        }
    }

    #[test]
    fn test_boot_loader_events() {
        let event_log = EventLog::try_from(FCOS_EVENT_LOG).expect("Can't parse the event log");
        let events = event_log
            .pcr_events(BOOT_LOADER_PCR_ID, &PcrHashMethod::Sha256)
            .expect("Can't get the events");

        let digest_of = |file_name_prefix: &str| {
            events
                .iter()
                .find(|(description, _)| {
                    description
                        .rsplit('/')
                        .next()
                        .is_some_and(|file_name| file_name.starts_with(file_name_prefix))
                })
                .map(|(_, digest)| hex::encode(digest))
        };

        assert_eq!(events.len(), 10);
        assert_eq!(
            events[0].0, "(hd0,gpt2)/EFI/fedora/grub.cfg",
            "the trailing NUL of GRUB strings is removed"
        );
        // `sha256sum` of the kernel and the initramfs of Fedora CoreOS 45.20261118.3.1
        assert_eq!(
            digest_of("vmlinuz").as_deref(),
            Some("c0d49448e85a403b1763967a186e54ccc91dc9cda1e04efb9dcbb9a14dce251f")
        );
        assert_eq!(
            digest_of("initramfs").as_deref(),
            Some("9a012fdc0adf1eb31794d75250da78e3b150023e360d30d6b45ae81070f53ec1")
        );
    }

    #[test]
    fn test_truncated_event_log() {
        let truncated = &FCOS_EVENT_LOG[..FCOS_EVENT_LOG.len() - 1];
        assert!(EventLog::try_from(truncated).is_err());
        assert!(EventLog::try_from(&[][..]).is_err());
    }
}
