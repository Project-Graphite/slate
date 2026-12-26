pub mod pad {
    #[allow(dead_code)]
    #[path = "../../../../../agent/src/collect/pad/clock.rs"]
    pub mod clock;
}

pub mod people {
    #[allow(dead_code)]
    #[path = "../../../../../agent/src/collect/people/when.rs"]
    pub mod when;

    pub mod rest {
        pub fn encoded(text: &str) -> String {
            text.bytes()
                .map(|byte| {
                    if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                        char::from(byte).to_string()
                    } else {
                        format!("%{byte:02X}")
                    }
                })
                .collect()
        }
    }
}

pub mod voice {
    #[allow(dead_code)]
    #[path = "../../../../../agent/src/collect/voice/phrases.rs"]
    pub mod phrases;
}
