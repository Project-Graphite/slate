use crate::config;
use ring::digest::{SHA256, digest};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair, KeyPair};
use rustls::ServerConfig;
use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use std::path::Path;
use std::{fs, io, slice};
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

pub struct Identity {
    pub certificate: CertificateDer<'static>,
    pub key: PrivatePkcs8KeyDer<'static>,
    pub fingerprint: [u8; 32],
}

impl Identity {
    pub fn load(folder: &Path) -> io::Result<Self> {
        let (certificate_path, key_path) =
            (folder.join("identity.crt"), folder.join("identity.key"));
        if let (Ok(certificate), Ok(sealed)) = (fs::read(&certificate_path), fs::read(&key_path)) {
            return Ok(Self::new(certificate, unprotect(&sealed)?));
        }
        let random = SystemRandom::new();
        let key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &random)
            .map_err(|_| io::Error::other("the identity key could not be created"))?;
        let certificate = certificate(key.as_ref(), &random)?;
        config::write(&key_path, &protect(key.as_ref())?)?;
        config::write(&certificate_path, &certificate)?;
        Ok(Self::new(certificate, key.as_ref().to_vec()))
    }

    fn new(certificate: Vec<u8>, key: Vec<u8>) -> Self {
        Self {
            fingerprint: sha256(&certificate),
            certificate: certificate.into(),
            key: key.into(),
        }
    }
}

pub fn tls_config(identity: Identity) -> Result<ServerConfig, rustls::Error> {
    #[expect(deprecated)]
    let provider = rustls::crypto::ring::default_provider();
    ServerConfig::builder_with_provider(provider.into())
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(vec![identity.certificate], identity.key.into())
}

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    digest(&SHA256, bytes)
        .as_ref()
        .try_into()
        .expect("SHA-256 is 32 bytes")
}

pub fn pairing_code(fingerprint: &[u8; 32], tablet: &[u8], pc: &[u8]) -> String {
    let hash = sha256(&[b"slate-pair-1".as_slice(), fingerprint, tablet, pc].concat());
    let number = u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]) % 1_000_000;
    format!("{:03} {:03}", number / 1_000, number % 1_000)
}

fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> {
    let body = parts.concat();
    let mut out = vec![tag];
    match body.len() {
        length @ 0..=127 => out.push(length as u8),
        length @ 128..=255 => out.extend([0x81, length as u8]),
        length => out.extend([0x82, (length >> 8) as u8, length as u8]),
    }
    out.extend(body);
    out
}

fn certificate(key: &[u8], random: &SystemRandom) -> io::Result<Vec<u8>> {
    let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, key, random)
        .map_err(|_| io::Error::other("the identity key is not usable"))?;
    let public = pair.public_key().as_ref();
    let ecdsa_sha256 = der(
        0x30,
        &[&[0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02]],
    );
    let name = der(
        0x30,
        &[&der(
            0x31,
            &[&der(
                0x30,
                &[&[0x06, 0x03, 0x55, 0x04, 0x03], &der(0x0c, &[b"Slate"])],
            )],
        )],
    );
    let validity = der(
        0x30,
        &[
            &der(0x17, &[b"260101000000Z"]),
            &der(0x18, &[b"20760101000000Z"]),
        ],
    );
    let public_key = der(
        0x30,
        &[
            &der(
                0x30,
                &[
                    &[0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01],
                    &[0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07],
                ],
            ),
            &der(0x03, &[&[0], public]),
        ],
    );
    let names = der(
        0xa3,
        &[&der(
            0x30,
            &[&der(
                0x30,
                &[
                    &[0x06, 0x03, 0x55, 0x1d, 0x11],
                    &der(0x04, &[&der(0x30, &[&der(0x82, &[b"slate"])])]),
                ],
            )],
        )],
    );
    let mut serial = sha256(public)[..16].to_vec();
    serial[0] = serial[0] & 0x7f | 0x40;
    let body = der(
        0x30,
        &[
            &[0xa0, 0x03, 0x02, 0x01, 0x02],
            &der(0x02, &[&serial]),
            &ecdsa_sha256,
            &name,
            &validity,
            &name,
            &public_key,
            &names,
        ],
    );
    let signature = pair
        .sign(random, &body)
        .map_err(|_| io::Error::other("the identity could not be signed"))?;
    Ok(der(
        0x30,
        &[
            &body,
            &ecdsa_sha256,
            &der(0x03, &[&[0], signature.as_ref()]),
        ],
    ))
}

fn protect(plain: &[u8]) -> io::Result<Vec<u8>> {
    transform(plain, |input, output| unsafe {
        CryptProtectData(
            input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            output,
        )
    })
}

fn unprotect(sealed: &[u8]) -> io::Result<Vec<u8>> {
    transform(sealed, |input, output| unsafe {
        CryptUnprotectData(
            input,
            None,
            None,
            None,
            None,
            CRYPTPROTECT_UI_FORBIDDEN,
            output,
        )
    })
}

fn transform(
    bytes: &[u8],
    run: impl FnOnce(*const CRYPT_INTEGER_BLOB, *mut CRYPT_INTEGER_BLOB) -> windows::core::Result<()>,
) -> io::Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: bytes.len() as u32,
        pbData: bytes.as_ptr().cast_mut(),
    };
    let mut output = CRYPT_INTEGER_BLOB::default();
    run(&input, &mut output)?;
    unsafe {
        let result = slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_generated_certificate_is_accepted_by_rustls() {
        let random = SystemRandom::new();
        let key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &random).unwrap();
        let certificate = certificate(key.as_ref(), &random).unwrap();
        tls_config(Identity::new(certificate, key.as_ref().to_vec())).unwrap();
    }

    #[test]
    fn the_pairing_code_matches_the_tablet() {
        assert_eq!(pairing_code(&[1; 32], &[2; 16], &[3; 16]), "823 701");
        assert_ne!(
            pairing_code(&[1; 32], &[2; 16], &[3; 16]),
            pairing_code(&[4; 32], &[2; 16], &[3; 16])
        );
    }

    #[test]
    fn sealed_bytes_come_back() {
        assert_eq!(unprotect(&protect(b"slate").unwrap()).unwrap(), b"slate");
    }
}
