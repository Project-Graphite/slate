use super::{said, xml};
use crate::apps::base64;
use crate::server::random;
use ring::digest::{SHA1_FOR_LEGACY_USE_ONLY, digest};
use windows::Win32::System::SystemInformation::GetSystemTime;

pub struct Onvif {
    pub address: String,
    pub user: String,
    pub password: String,
}

pub struct Mover {
    address: String,
    profile: String,
}

impl Onvif {
    fn ask(&self, to: &str, body: &str) -> Result<String, String> {
        let now = unsafe { GetSystemTime() };
        let created = format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond
        );
        let nonce = random::<16>().map_err(|error| error.to_string())?;
        super::agent()
            .post(to)
            .header("Content-Type", "application/soap+xml; charset=utf-8")
            .send(envelope(&self.user, &self.password, &nonce, &created, body))
            .and_then(|mut reply| reply.body_mut().read_to_string())
            .map_err(|error| said("The camera's ONVIF service", error))
    }

    pub fn mover(&self) -> Result<Mover, String> {
        let capabilities = self.ask(
            &self.address,
            r#"<GetCapabilities xmlns="http://www.onvif.org/ver10/device/wsdl"><Category>All</Category></GetCapabilities>"#,
        )?;
        let service = |name: &str| {
            xml::elements(&capabilities, name)
                .iter()
                .find_map(|part| {
                    xml::elements(&part.inside, "XAddr")
                        .into_iter()
                        .next()
                        .map(|address| address.text)
                })
                .ok_or_else(|| "The camera does not offer moving".to_owned())
        };
        let profiles = self.ask(
            &service("Media")?,
            r#"<GetProfiles xmlns="http://www.onvif.org/ver10/media/wsdl"/>"#,
        )?;
        Ok(Mover {
            address: service("PTZ")?,
            profile: xml::elements(&profiles, "Profiles")
                .into_iter()
                .find_map(|profile| profile.attributes.get("token").cloned())
                .ok_or("The camera has no picture profile")?,
        })
    }

    pub fn movement(&self, mover: &Mover, speed: Option<[f64; 3]>) -> Result<(), String> {
        let profile = xml::escaped(&mover.profile);
        let body = match speed {
            Some([x, y, zoom]) => format!(
                r#"<ContinuousMove xmlns="http://www.onvif.org/ver20/ptz/wsdl"><ProfileToken>{profile}</ProfileToken><Velocity><PanTilt x="{x}" y="{y}" xmlns="http://www.onvif.org/ver10/schema"/><Zoom x="{zoom}" xmlns="http://www.onvif.org/ver10/schema"/></Velocity><Timeout>PT3S</Timeout></ContinuousMove>"#
            ),
            None => format!(
                r#"<Stop xmlns="http://www.onvif.org/ver20/ptz/wsdl"><ProfileToken>{profile}</ProfileToken><PanTilt>true</PanTilt><Zoom>true</Zoom></Stop>"#
            ),
        };
        self.ask(&mover.address, &body).map(drop)
    }
}

fn envelope(user: &str, password: &str, nonce: &[u8], created: &str, body: &str) -> String {
    let proof = base64(
        digest(
            &SHA1_FOR_LEGACY_USE_ONLY,
            &[nonce, created.as_bytes(), password.as_bytes()].concat(),
        )
        .as_ref(),
    );
    format!(
        r#"<?xml version="1.0" encoding="utf-8"?><s:Envelope xmlns:s="http://www.w3.org/2003/05/soap-envelope"><s:Header><Security xmlns="http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-secext-1.0.xsd"><UsernameToken><Username>{}</Username><Password Type="http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-username-token-profile-1.0#PasswordDigest">{proof}</Password><Nonce EncodingType="http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-soap-message-security-1.0#Base64Binary">{}</Nonce><Created xmlns="http://docs.oasis-open.org/wss/2004/01/oasis-200401-wss-wssecurity-utility-1.0.xsd">{created}</Created></UsernameToken></Security></s:Header><s:Body>{body}</s:Body></s:Envelope>"#,
        xml::escaped(user),
        base64(nonce),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_password_is_proved_and_never_sent() {
        let sent = envelope(
            "admin",
            "userpassword",
            b"nonce",
            "2010-09-16T07:50:45Z",
            "<x/>",
        );
        assert!(sent.contains("<Username>admin</Username>") && !sent.contains("userpassword"));
        assert!(sent.contains("PasswordDigest"));
    }
}
