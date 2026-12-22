use ring::digest::{SHA256, digest};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{
    CertificateError, ClientConfig, ClientConnection, DigitallySignedStruct, Error,
    SignatureScheme, StreamOwned,
};
use std::io;
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Security::Cryptography::{
    AUTHTYPE_SERVER, CERT_CHAIN_PARA, CERT_CHAIN_POLICY_PARA, CERT_CHAIN_POLICY_SSL,
    CERT_CHAIN_POLICY_STATUS, CERT_CONTEXT, CERT_OPEN_STORE_FLAGS, CERT_QUERY_ENCODING_TYPE,
    CERT_STORE_ADD_ALWAYS, CERT_STORE_PROV_MEMORY, CertAddEncodedCertificateToStore,
    CertCloseStore, CertFreeCertificateChain, CertFreeCertificateContext, CertGetCertificateChain,
    CertOpenStore, CertVerifyCertificateChainPolicy, HTTPSPolicyCallbackData, X509_ASN_ENCODING,
};
use windows::core::{HSTRING, PWSTR};

pub type Secure = StreamOwned<ClientConnection, TcpStream>;

pub enum Trust {
    Windows,
    Pinned(String),
}

#[derive(Debug)]
struct Verifier {
    pinned: Option<String>,
    seen: Mutex<String>,
    algorithms: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        leaf: &CertificateDer<'_>,
        others: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        let print = digest(&SHA256, leaf)
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let trusted = match &self.pinned {
            Some(pinned) => pinned.is_empty() || *pinned == print,
            None => windows_trusts(leaf, others, &name.to_str()).map_err(|error| {
                Error::General(format!("Windows could not check it: {}", error.message()))
            })?,
        };
        *self.seen.lock().unwrap() = print;
        trusted
            .then(ServerCertVerified::assertion)
            .ok_or(Error::InvalidCertificate(
                CertificateError::ApplicationVerificationFailure,
            ))
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, certificate, signed, &self.algorithms)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signed: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, certificate, signed, &self.algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algorithms.supported_schemes()
    }
}

fn windows_trusts(
    leaf: &[u8],
    others: &[CertificateDer<'_>],
    name: &str,
) -> windows::core::Result<bool> {
    unsafe {
        let store = CertOpenStore(
            CERT_STORE_PROV_MEMORY,
            CERT_QUERY_ENCODING_TYPE(0),
            None,
            CERT_OPEN_STORE_FLAGS(0),
            None,
        )?;
        let judged = (|| {
            for other in others {
                CertAddEncodedCertificateToStore(
                    Some(store),
                    X509_ASN_ENCODING,
                    other,
                    CERT_STORE_ADD_ALWAYS,
                    None,
                )?;
            }
            let mut context: *mut CERT_CONTEXT = std::ptr::null_mut();
            CertAddEncodedCertificateToStore(
                Some(store),
                X509_ASN_ENCODING,
                leaf,
                CERT_STORE_ADD_ALWAYS,
                Some(&mut context),
            )?;
            let mut chain = std::ptr::null_mut();
            let built = CertGetCertificateChain(
                None,
                context,
                None,
                Some(store),
                &CERT_CHAIN_PARA {
                    cbSize: size_of::<CERT_CHAIN_PARA>() as u32,
                    ..Default::default()
                },
                0,
                None,
                &mut chain,
            );
            let _ = CertFreeCertificateContext(Some(context));
            built?;
            let name = HSTRING::from(name);
            let mut https = HTTPSPolicyCallbackData {
                dwAuthType: AUTHTYPE_SERVER,
                pwszServerName: PWSTR(name.as_ptr().cast_mut()),
                ..Default::default()
            };
            https.Anonymous.cbSize = size_of::<HTTPSPolicyCallbackData>() as u32;
            let mut status = CERT_CHAIN_POLICY_STATUS {
                cbSize: size_of::<CERT_CHAIN_POLICY_STATUS>() as u32,
                ..Default::default()
            };
            let judged = CertVerifyCertificateChainPolicy(
                CERT_CHAIN_POLICY_SSL,
                chain,
                &CERT_CHAIN_POLICY_PARA {
                    cbSize: size_of::<CERT_CHAIN_POLICY_PARA>() as u32,
                    pvExtraPolicyPara: (&raw mut https).cast(),
                    ..Default::default()
                },
                &mut status,
            )
            .as_bool();
            CertFreeCertificateChain(chain);
            Ok(judged && status.dwError == 0)
        })();
        let _ = CertCloseStore(Some(store), 0);
        judged
    }
}

pub fn dial(host: &str, port: u16, patience: Duration) -> io::Result<TcpStream> {
    let mut last = io::Error::from(io::ErrorKind::HostUnreachable);
    for address in (host, port).to_socket_addrs()? {
        match TcpStream::connect_timeout(&address, patience) {
            Ok(stream) => {
                stream.set_read_timeout(Some(patience))?;
                stream.set_write_timeout(Some(patience))?;
                stream.set_nodelay(true)?;
                return Ok(stream);
            }
            Err(error) => last = error,
        }
    }
    Err(last)
}

pub fn secure(mut stream: TcpStream, host: &str, trust: Trust) -> io::Result<(Secure, String)> {
    #[expect(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(Verifier {
        pinned: match trust {
            Trust::Windows => None,
            Trust::Pinned(print) => Some(print),
        },
        seen: Mutex::default(),
        algorithms: provider.signature_verification_algorithms,
    });
    let config = ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(io::Error::other)?
        .dangerous()
        .with_custom_certificate_verifier(verifier.clone())
        .with_no_client_auth();
    let name = ServerName::try_from(host.to_owned()).map_err(io::Error::other)?;
    let mut connection = ClientConnection::new(Arc::new(config), name).map_err(io::Error::other)?;
    while connection.is_handshaking() {
        connection.complete_io(&mut stream)?;
    }
    let seen = verifier.seen.lock().unwrap().clone();
    Ok((StreamOwned::new(connection, stream), seen))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PATIENCE: Duration = Duration::from_secs(5);

    #[test]
    #[ignore = "asks real web servers"]
    fn windows_decides_which_servers_are_trusted() {
        let ask = |host: &str, trust| {
            secure(dial(host, 443, PATIENCE).unwrap(), host, trust).map(|(_, print)| print)
        };
        let print = ask("github.com", Trust::Windows).unwrap();
        assert_eq!(print.len(), 64);
        assert_eq!(
            ask("github.com", Trust::Pinned(print.clone())).unwrap(),
            print
        );
        assert!(ask("github.com", Trust::Pinned("00".repeat(32))).is_err());
        for bad in [
            "expired.badssl.com",
            "wrong.host.badssl.com",
            "self-signed.badssl.com",
        ] {
            assert!(ask(bad, Trust::Windows).is_err(), "{bad} was trusted");
        }
    }
}
