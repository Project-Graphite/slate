use super::devices::{default_id, endpoints};
use windows::Win32::Media::Audio::{eCapture, eCommunications, eRender};

#[derive(Clone, Debug, PartialEq)]
pub struct Way {
    pub output: String,
    pub microphone: String,
    pub device: String,
    pub name: String,
    pub usual: bool,
}

pub struct Device {
    id: String,
    name: String,
}

impl Device {
    fn parts(&self) -> (&str, &str) {
        self.name
            .rsplit_once(" (")
            .map_or((&self.name, ""), |(own, maker)| {
                (own, maker.trim_end_matches(')'))
            })
    }
}

fn feeds(output: &Device, microphone: &Device) -> bool {
    let ((out, maker), (into, other)) = (output.parts(), microphone.parts());
    maker == other
        && (maker.contains("SteelSeries Sonar") && out == into
            || maker.contains("VB-Audio") && !out.ends_with("16ch"))
}

fn way(outputs: &[Device], microphones: &[Device], calls: &str) -> Option<Way> {
    microphones
        .iter()
        .filter_map(|microphone| {
            Some((
                outputs.iter().find(|out| feeds(out, microphone))?,
                microphone,
            ))
        })
        .min_by_key(|(_, microphone)| {
            let (own, maker) = microphone.parts();
            (
                microphone.id != calls,
                !maker.contains("Sonar"),
                own.contains("Out A"),
            )
        })
        .map(|(output, microphone)| Way {
            output: output.id.clone(),
            microphone: microphone.parts().0.to_owned(),
            device: microphone.id.clone(),
            name: microphone.name.clone(),
            usual: microphone.id == calls,
        })
}

pub fn found() -> Option<Way> {
    let listed = |flow| {
        endpoints(flow)
            .unwrap_or_default()
            .into_iter()
            .map(|device| Device {
                id: device.id,
                name: device.name,
            })
            .collect::<Vec<_>>()
    };
    way(
        &listed(eRender),
        &listed(eCapture),
        &default_id(eCapture, eCommunications).unwrap_or_default(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn devices(names: &[&str]) -> Vec<Device> {
        names
            .iter()
            .map(|name| Device {
                id: (*name).to_owned(),
                name: (*name).to_owned(),
            })
            .collect()
    }

    const SONAR: &str = "SteelSeries Sonar - Microphone (SteelSeries Sonar Virtual Audio Device)";
    const CABLE: &str = "CABLE Output (VB-Audio Virtual Cable)";

    #[test]
    fn a_virtual_microphone_is_found_by_the_output_that_feeds_it() {
        let outputs = devices(&[
            "Headphones (USB Audio)",
            "SteelSeries Sonar - Chat (SteelSeries Sonar Virtual Audio Device)",
            SONAR,
            "CABLE In 16ch (VB-Audio Virtual Cable)",
            "Renamed by someone (VB-Audio Virtual Cable)",
        ]);
        let microphones = devices(&["Microphone (USB Audio)", CABLE, SONAR]);
        let found = |calls| way(&outputs, &microphones, calls).unwrap();
        assert_eq!(found("").output, SONAR);
        assert_eq!(found("Microphone (USB Audio)").output, SONAR);
        assert_eq!(
            found(CABLE),
            Way {
                output: "Renamed by someone (VB-Audio Virtual Cable)".to_owned(),
                microphone: "CABLE Output".to_owned(),
                device: CABLE.to_owned(),
                name: CABLE.to_owned(),
                usual: true,
            }
        );
    }

    #[test]
    fn voicemeeter_offers_the_microphone_side_first() {
        let maker = "(VB-Audio Voicemeeter VAIO)";
        let outputs = devices(&[&format!("Voicemeeter Input {maker}")]);
        let microphones = devices(&[
            &format!("Voicemeeter Out A1 {maker}"),
            &format!("Voicemeeter Out B1 {maker}"),
        ]);
        assert_eq!(
            way(&outputs, &microphones, "").unwrap().microphone,
            "Voicemeeter Out B1"
        );
    }

    #[test]
    fn an_ordinary_pc_has_no_way_into_the_call() {
        let headset = devices(&["Headset (USB Audio)"]);
        assert_eq!(way(&headset, &headset, "Headset (USB Audio)"), None);
    }
}
