use super::rpc::{Failure, Rpc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const BASE: [&str; 4] = [
    "rpc",
    "rpc.voice.read",
    "rpc.voice.write",
    "rpc.notifications.read",
];
const EXTRA: [&str; 3] = [
    "rpc.screenshare.read",
    "rpc.screenshare.write",
    "messages.read",
];
const CONSENT: Duration = Duration::from_secs(120);
const RENEW: u64 = 24 * 60 * 60;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub id: String,
    pub secret: String,
    pub access: Option<String>,
    pub refresh: Option<String>,
    pub expires: u64,
    pub refused: bool,
}

#[derive(Debug, PartialEq)]
pub enum Step {
    Refused,
    NeedsLogin,
    Resume,
    Authorize,
}

pub fn step(saved: &Saved, asked: bool) -> Step {
    if saved.refused {
        Step::Refused
    } else if saved.access.is_some() {
        Step::Resume
    } else if asked {
        Step::Authorize
    } else {
        Step::NeedsLogin
    }
}

pub type Exchange<'a> = &'a dyn Fn(&[(&str, &str)]) -> Result<Value, Failure>;

pub fn exchange(form: &[(&str, &str)]) -> Result<Value, Failure> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(15)))
        .user_agent("slate")
        .build()
        .into();
    match agent
        .post("https://discord.com/api/oauth2/token")
        .send_form(form.iter().copied())
    {
        Ok(mut reply) => reply.body_mut().read_json().map_err(|_| Failure::Silent),
        Err(ureq::Error::StatusCode(400 | 401)) => Err(Failure::Refused(
            "the client secret, or the redirect http://127.0.0.1, is wrong".to_owned(),
        )),
        Err(_) => Err(Failure::Silent),
    }
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs())
}

impl Saved {
    fn take(&mut self, tokens: &Value) -> Result<(), Failure> {
        let text = |key: &str| tokens[key].as_str().map(str::to_owned);
        self.access = Some(text("access_token").ok_or(Failure::Silent)?);
        self.refresh = text("refresh_token");
        self.expires = now() + tokens["expires_in"].as_u64().unwrap_or(3_600);
        Ok(())
    }

    pub fn forget(&mut self) {
        self.access = None;
        self.refresh = None;
        self.expires = 0;
    }

    fn renew(&mut self, exchange: Exchange) -> Result<(), Failure> {
        let Some(refresh) = self.refresh.clone() else {
            self.forget();
            return Ok(());
        };
        match exchange(&[
            ("grant_type", "refresh_token"),
            ("refresh_token", &refresh),
            ("client_id", &self.id),
            ("client_secret", &self.secret),
        ]) {
            Ok(tokens) => self.take(&tokens),
            Err(Failure::Refused(_)) => {
                self.forget();
                Ok(())
            }
            Err(failure) => Err(failure),
        }
    }

    fn authenticate(&self, rpc: &Rpc) -> Result<Value, Failure> {
        rpc.ask("AUTHENTICATE", json!({"access_token": self.access}))
    }

    fn authorize(&mut self, rpc: &Rpc, exchange: Exchange) -> Result<Value, Failure> {
        let ask = |scopes: Vec<&str>| {
            rpc.send(
                json!({"cmd": "AUTHORIZE", "args": {"client_id": self.id, "scopes": scopes, "response_type": "code"}}),
                CONSENT,
            )
        };
        let granted = match ask(BASE.into_iter().chain(EXTRA).collect()) {
            Err(Failure::Refused(why)) if why.contains("invalid_scope") => ask(BASE.to_vec()),
            granted => granted,
        };
        let granted = granted.inspect_err(|failure| self.refused = *failure != Failure::Gone)?;
        let tokens = exchange(&[
            ("grant_type", "authorization_code"),
            ("code", granted["code"].as_str().ok_or(Failure::Silent)?),
            ("redirect_uri", "http://127.0.0.1"),
            ("client_id", &self.id),
            ("client_secret", &self.secret),
        ])
        .inspect_err(|failure| self.refused = matches!(failure, Failure::Refused(_)))?;
        self.take(&tokens)?;
        self.authenticate(rpc)
    }

    pub fn log_in(&mut self, rpc: &Rpc, asked: bool, exchange: Exchange) -> Result<Value, Failure> {
        if self.access.is_some() {
            if self.expires < now() + RENEW {
                self.renew(exchange)?;
            }
            if self.access.is_some() {
                match self.authenticate(rpc) {
                    Err(Failure::Refused(_)) => {
                        self.renew(exchange)?;
                        if self.access.is_some() {
                            match self.authenticate(rpc) {
                                Err(Failure::Refused(_)) => self.forget(),
                                done => return done,
                            }
                        }
                    }
                    done => return done,
                }
            }
        }
        if step(self, asked) == Step::Authorize {
            return self.authorize(rpc, exchange);
        }
        Err(Failure::Refused(
            "the saved sign-in no longer works".to_owned(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::discord::rpc::fake::{self, Heard};

    fn app(access: Option<&str>) -> Saved {
        Saved {
            id: "42".to_owned(),
            secret: "not-a-real-secret".to_owned(),
            access: access.map(str::to_owned),
            refresh: access.map(|_| "refresh".to_owned()),
            expires: access.map_or(0, |_| now() + 7 * RENEW),
            refused: false,
        }
    }

    fn discord(authorize: fn(&Value) -> Value) -> (Rpc, Heard) {
        let (pipes, heard) = fake::discord(move |request| {
            vec![match request["cmd"].as_str() {
                Some("AUTHORIZE") => authorize(request),
                _ if request["args"]["access_token"] == "stale" => {
                    fake::error(request, "Invalid access token")
                }
                _ => fake::reply(request, json!({"user": {"id": "7"}})),
            }]
        });
        (Rpc::connect(&pipes, "42").unwrap().0, heard)
    }

    fn approves(request: &Value) -> Value {
        fake::reply(request, json!({"code": "code"}))
    }

    fn tokens(_: &[(&str, &str)]) -> Result<Value, Failure> {
        Ok(json!({"access_token": "fresh", "refresh_token": "next", "expires_in": 604_800}))
    }

    fn rejected(_: &[(&str, &str)]) -> Result<Value, Failure> {
        Err(Failure::Refused("invalid_grant".to_owned()))
    }

    fn asked_for_consent(heard: &Heard) -> usize {
        heard
            .lock()
            .unwrap()
            .iter()
            .filter(|(_, body)| body["cmd"] == "AUTHORIZE")
            .count()
    }

    #[test]
    fn the_next_step_follows_from_what_is_saved() {
        assert_eq!(step(&app(None), false), Step::NeedsLogin);
        assert_eq!(step(&app(None), true), Step::Authorize);
        assert_eq!(step(&app(Some("a")), false), Step::Resume);
        let refused = Saved {
            refused: true,
            ..app(None)
        };
        assert_eq!(step(&refused, true), Step::Refused);
    }

    #[test]
    fn an_approved_sign_in_keeps_its_tokens() {
        let (rpc, _) = discord(approves);
        let mut saved = app(None);
        let signed = saved.log_in(&rpc, true, &tokens).unwrap();
        assert_eq!(signed["user"]["id"], "7");
        assert_eq!(saved.access.as_deref(), Some("fresh"));
        assert!(!saved.refused);
    }

    #[test]
    fn a_refused_sign_in_is_remembered() {
        let (rpc, heard) = discord(|request| fake::error(request, "access_denied"));
        let mut saved = app(None);
        assert!(saved.log_in(&rpc, true, &tokens).is_err());
        assert!(saved.refused);
        assert_eq!(step(&saved, true), Step::Refused);
        assert_eq!(asked_for_consent(&heard), 1);
    }

    #[test]
    fn scopes_discord_does_not_know_are_left_out() {
        let (rpc, heard) = discord(|request| {
            if request["args"]["scopes"].as_array().unwrap().len() > BASE.len() {
                fake::error(request, "OAuth2 Error: invalid_scope")
            } else {
                approves(request)
            }
        });
        assert!(app(None).log_in(&rpc, true, &tokens).is_ok());
        assert_eq!(asked_for_consent(&heard), 2);
    }

    #[test]
    fn a_saved_sign_in_never_asks_again() {
        let (rpc, heard) = discord(approves);
        assert!(app(Some("good")).log_in(&rpc, false, &tokens).is_ok());
        let mut stale = app(Some("stale"));
        assert!(stale.log_in(&rpc, false, &tokens).is_ok());
        assert_eq!(stale.access.as_deref(), Some("fresh"));
        let mut revoked = app(Some("stale"));
        assert!(revoked.log_in(&rpc, false, &rejected).is_err());
        assert_eq!(step(&revoked, false), Step::NeedsLogin);
        assert!(!revoked.refused);
        assert_eq!(asked_for_consent(&heard), 0);
    }

    #[test]
    fn a_token_service_that_does_not_answer_is_not_a_refusal() {
        let (rpc, _) = discord(approves);
        let mut saved = app(None);
        let silent = |_: &[(&str, &str)]| Err(Failure::Silent);
        assert_eq!(saved.log_in(&rpc, true, &silent), Err(Failure::Silent));
        assert!(!saved.refused);
    }

    #[test]
    fn discord_closing_during_the_prompt_is_not_a_refusal() {
        let (rpc, _) = discord(approves);
        rpc.close();
        let mut saved = app(None);
        assert_eq!(saved.log_in(&rpc, true, &tokens), Err(Failure::Gone));
        assert!(!saved.refused);
    }
}
