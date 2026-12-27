use super::Site;

pub struct Button {
    pub name: String,
    pub id: String,
    pub in_menu: bool,
}

pub struct Place {
    pub window: usize,
    pub shrunk: bool,
    pub address: Option<String>,
    pub buttons: Vec<Button>,
}

#[derive(Debug, PartialEq)]
pub enum Doubt {
    Nothing,
    Several,
}

const IDS: [(&str, &str); 1] = [("teams", "hangup-button")];

const LEAVE: &[&str] = &[
    "leave call",
    "leave the call",
    "leave meeting",
    "leave the meeting",
    "leave huddle",
    "leave webinar",
    "leave video call",
    "leave voice call",
    "leave conference",
    "end call",
    "end the call",
    "end voice call",
    "end video call",
    "hang up",
    "hang up call",
    "disconnect call",
    "anruf verlassen",
    "videoanruf verlassen",
    "besprechung verlassen",
    "meeting verlassen",
    "huddle verlassen",
    "gespräch verlassen",
    "anruf beenden",
    "gespräch beenden",
    "auflegen",
    "quitter l'appel",
    "quitter l'appel vidéo",
    "quitter la réunion",
    "quitter la visioconférence",
    "terminer l'appel",
    "mettre fin à l'appel",
    "raccrocher",
    "abandonar llamada",
    "abandonar la llamada",
    "abandonar reunión",
    "abandonar la reunión",
    "abandonar videollamada",
    "abandonar la videollamada",
    "salir de la llamada",
    "salir de la reunión",
    "salir de la videollamada",
    "finalizar llamada",
    "finalizar la llamada",
    "terminar llamada",
    "colgar",
    "sair da chamada",
    "sair da ligação",
    "sair da reunião",
    "sair da videochamada",
    "encerrar chamada",
    "encerrar a chamada",
    "encerrar ligação",
    "terminar chamada",
    "desligar chamada",
    "abbandona chiamata",
    "abbandona la chiamata",
    "abbandona riunione",
    "abbandona la riunione",
    "esci dalla chiamata",
    "esci dalla riunione",
    "termina chiamata",
    "termina la chiamata",
    "chiudi chiamata",
    "riaggancia",
    "gesprek verlaten",
    "vergadering verlaten",
    "oproep verlaten",
    "gesprek beëindigen",
    "oproep beëindigen",
    "ophangen",
    "lämna samtal",
    "lämna samtalet",
    "lämna mötet",
    "avsluta samtal",
    "avsluta samtalet",
    "lägg på",
    "forlad opkald",
    "forlad opkaldet",
    "forlad mødet",
    "afslut opkald",
    "læg på",
    "forlat samtalen",
    "forlat anropet",
    "forlat møtet",
    "avslutt samtalen",
    "avslutt anrop",
    "legg på",
    "poistu puhelusta",
    "poistu kokouksesta",
    "lopeta puhelu",
    "katkaise puhelu",
    "opuść rozmowę",
    "opuść połączenie",
    "opuść spotkanie",
    "zakończ połączenie",
    "zakończ rozmowę",
    "opustit hovor",
    "opustit schůzku",
    "ukončit hovor",
    "zavěsit",
    "opustiť hovor",
    "opustiť schôdzu",
    "ukončiť hovor",
    "zavesiť",
    "hívás befejezése",
    "hívás bontása",
    "kilépés a hívásból",
    "megbeszélés elhagyása",
    "părăsește apelul",
    "părăsește întâlnirea",
    "încheie apelul",
    "închide apelul",
    "αποχώρηση από την κλήση",
    "αποχώρηση από τη σύσκεψη",
    "τερματισμός κλήσης",
    "aramadan ayrıl",
    "görüşmeden ayrıl",
    "toplantıdan ayrıl",
    "aramayı bitir",
    "aramayı sonlandır",
    "görüşmeyi sonlandır",
    "покинуть звонок",
    "покинуть вызов",
    "покинуть встречу",
    "покинуть видеовстречу",
    "покинуть собрание",
    "покинуть конференцию",
    "выйти из звонка",
    "выйти из встречи",
    "завершить звонок",
    "завершить вызов",
    "положить трубку",
    "вийти з виклику",
    "вийти із зустрічі",
    "покинути зустріч",
    "завершити виклик",
    "завершити дзвінок",
    "покласти слухавку",
    "مغادرة المكالمة",
    "مغادرة الاجتماع",
    "ترك المكالمة",
    "الخروج من المكالمة",
    "إنهاء المكالمة",
    "إنهاء الاتصال",
    "יציאה מהשיחה",
    "עזיבת השיחה",
    "עזיבת הפגישה",
    "סיום השיחה",
    "कॉल छोड़ें",
    "कॉल से बाहर निकलें",
    "कॉल समाप्त करें",
    "कॉल खत्म करें",
    "मीटिंग छोड़ें",
    "मीटिंग से बाहर निकलें",
    "tinggalkan panggilan",
    "tinggalkan rapat",
    "keluar dari panggilan",
    "akhiri panggilan",
    "tutup panggilan",
    "rời khỏi cuộc gọi",
    "rời cuộc gọi",
    "rời khỏi cuộc họp",
    "kết thúc cuộc gọi",
    "ออกจากการโทร",
    "ออกจากการประชุม",
    "สิ้นสุดการโทร",
    "วางสาย",
    "通話から退出",
    "通話から退出する",
    "通話を終了",
    "通話を終了する",
    "会議から退出",
    "会議から退出する",
    "ミーティングを退出",
    "ミーティングから退出",
    "ハドルミーティングを退出する",
    "통화에서 나가기",
    "통화 종료",
    "회의 나가기",
    "회의에서 나가기",
    "전화 끊기",
    "退出通话",
    "离开通话",
    "结束通话",
    "离开会议",
    "退出会议",
    "挂断",
    "退出通話",
    "離開通話",
    "結束通話",
    "離開會議",
    "退出會議",
    "掛斷",
];

const JUST_LEAVE: &str = "just leave the call";

const SHORT: [(&[&str], &[&str]); 2] = [
    (
        &["teams", "zoom", "webex"],
        &[
            "leave",
            "verlassen",
            "quitter",
            "salir",
            "abandonar",
            "sair",
            "esci",
            "abbandona",
            "verlaten",
            "lämna",
            "forlad",
            "forlat",
            "poistu",
            "opuść",
            "opustit",
            "opustiť",
            "kilépés",
            "părăsește",
            "αποχώρηση",
            "ayrıl",
            "выйти",
            "покинуть",
            "вийти",
            "مغادرة",
            "יציאה",
            "छोड़ें",
            "tinggalkan",
            "keluar",
            "rời khỏi",
            "ออก",
            "退出",
            "나가기",
            "离开",
            "離開",
        ],
    ),
    (
        &["discord"],
        &[
            "disconnect",
            "trennen",
            "verbindung trennen",
            "déconnecter",
            "se déconnecter",
            "déconnexion",
            "desconectar",
            "desconectarse",
            "disconnetti",
            "disconnettiti",
            "verbinding verbreken",
            "koppla från",
            "afbryd",
            "afbryd forbindelse",
            "koble fra",
            "katkaise yhteys",
            "rozłącz",
            "rozłącz się",
            "odpojit",
            "lecsatlakozás",
            "deconectare",
            "αποσύνδεση",
            "bağlantıyı kes",
            "отключиться",
            "від'єднатися",
            "قطع الاتصال",
            "डिस्कनेक्ट करें",
            "ngắt kết nối",
            "ตัดการเชื่อมต่อ",
            "切断",
            "연결 끊기",
            "断开连接",
            "中斷連線",
        ],
    ),
];

const BESIDE: &[&str] = &[
    "mute",
    "deafen",
    "microphone",
    "camera",
    "video",
    "stumm",
    "kamera",
    "le micro",
    "mikro",
    "caméra",
    "vidéo",
    "muet",
    "micrófono",
    "cámara",
    "silenciar",
    "câmera",
    "câmara",
    "microfon",
    "videocamera",
    "dempen",
    "wycisz",
    "микрофон",
    "камер",
    "видео",
    "мікрофон",
    "μικρόφων",
    "κάμερα",
    "ميكروفون",
    "كاميرا",
    "माइक",
    "कैमरा",
    "マイク",
    "ミュート",
    "カメラ",
    "麦克风",
    "麥克風",
    "마이크",
    "카메라",
];

fn plain(name: &str) -> String {
    let mut name = name.trim();
    if let Some((front, _)) = name
        .strip_suffix([')', '）'])
        .and_then(|inside| inside.rsplit_once(['(', '（']))
    {
        name = front;
    }
    if let Some((front, keys)) = name.rsplit_once(',')
        && keys.contains('+')
    {
        name = front;
    }
    name.trim_matches(|letter: char| letter.is_whitespace() || ".…!:".contains(letter))
        .replace('’', "'")
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn says_leave(name: &str) -> bool {
    LEAVE.contains(&name)
}

fn certainty(service: Option<&str>, beside: bool, button: &Button) -> u8 {
    let name = plain(&button.name);
    let of = |services: &[&str]| service.is_some_and(|service| services.contains(&service));
    if IDS
        .iter()
        .any(|(service, id)| of(&[service]) && button.id == *id)
    {
        3
    } else if (service.is_some() || beside) && says_leave(&name) {
        2
    } else if beside
        && SHORT
            .iter()
            .any(|(services, words)| of(services) && words.contains(&name.as_str()))
    {
        1
    } else {
        0
    }
}

pub fn leave_button(program: Option<&str>, places: &[Place]) -> Result<(usize, usize), Doubt> {
    let mut found = Vec::<(u8, usize, usize)>::new();
    for (at, place) in places.iter().enumerate() {
        let site = place.address.as_deref().and_then(Site::at);
        let service = program.or(site.map(|site| site.id));
        let beside = place.buttons.iter().any(|button| {
            let name = plain(&button.name);
            BESIDE.iter().any(|word| name.contains(word))
        });
        for (number, button) in place.buttons.iter().enumerate() {
            let sure = certainty(service, beside, button);
            if sure == 0 || button.in_menu {
                continue;
            }
            match found
                .iter_mut()
                .find(|(_, other, _)| places[*other].window == place.window)
            {
                Some(best) if best.0 >= sure => {}
                Some(best) => *best = (sure, at, number),
                None => found.push((sure, at, number)),
            }
        }
    }
    if found.iter().any(|(_, at, _)| !places[*at].shrunk) {
        found.retain(|(_, at, _)| !places[*at].shrunk);
    }
    match found.as_slice() {
        [] => Err(Doubt::Nothing),
        [(_, at, number)] => Ok((*at, *number)),
        _ => Err(Doubt::Several),
    }
}

pub fn second_button(pressed: &str, places: &[Place]) -> Option<(usize, usize)> {
    let pressed = plain(pressed);
    places.iter().enumerate().find_map(|(at, place)| {
        let number = place.buttons.iter().position(|button| {
            let name = plain(&button.name);
            name != pressed && (name == JUST_LEAVE || says_leave(&name))
        })?;
        Some((at, number))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(name: &str) -> Button {
        Button {
            name: name.to_owned(),
            id: String::new(),
            in_menu: false,
        }
    }

    fn place(window: usize, address: Option<&str>, names: &[&str]) -> Place {
        Place {
            window,
            shrunk: false,
            address: address.map(str::to_owned),
            buttons: names.iter().map(|name| button(name)).collect(),
        }
    }

    fn pressed(program: Option<&str>, places: &[Place]) -> Result<String, Doubt> {
        leave_button(program, places).map(|(at, number)| places[at].buttons[number].name.clone())
    }

    #[test]
    fn every_phrase_is_kept_the_way_it_is_compared() {
        let short = SHORT.iter().flat_map(|(_, words)| words.iter());
        for phrase in LEAVE.iter().chain(short).chain(BESIDE) {
            assert_eq!(plain(phrase), *phrase);
        }
        for phrase in LEAVE {
            assert_eq!(LEAVE.iter().filter(|other| *other == phrase).count(), 1);
        }
    }

    #[test]
    fn a_shortcut_or_a_full_stop_does_not_hide_the_words() {
        assert_eq!(plain("Leave (Ctrl+Shift+H)"), "leave");
        assert_eq!(plain("Leave, Alt+Q"), "leave");
        assert_eq!(plain("  Quitter l’appel… "), "quitter l'appel");
        assert_eq!(plain("退出（Ctrl+Shift+H）"), "退出");
    }

    #[test]
    fn a_meeting_page_is_left_in_any_known_language() {
        let meet = Some("https://meet.google.com/abc-defg-hij");
        for name in [
            "Leave call",
            "Anruf verlassen",
            "Quitter l’appel",
            "مغادرة المكالمة",
            "通話から退出",
        ] {
            let places = [place(
                1,
                meet,
                &["Turn off camera", name, "Chat with everyone"],
            )];
            assert_eq!(pressed(None, &places), Ok(name.to_owned()));
        }
    }

    #[test]
    fn a_short_word_counts_only_in_an_app_that_uses_it_and_beside_a_microphone() {
        let zoom = [place(1, None, &["Mute", "Start Video", "Leave"])];
        assert_eq!(pressed(Some("zoom"), &zoom), Ok("Leave".to_owned()));
        assert_eq!(pressed(Some("whatsapp"), &zoom), Err(Doubt::Nothing));
        let settings = [place(1, None, &["Disconnect", "Add account"])];
        assert_eq!(pressed(Some("discord"), &settings), Err(Doubt::Nothing));
        let voice = [place(1, None, &["Disconnect", "Mute", "Deafen"])];
        assert_eq!(
            pressed(Some("discord"), &voice),
            Ok("Disconnect".to_owned())
        );
        assert_eq!(pressed(Some("zoom"), &voice), Err(Doubt::Nothing));
    }

    #[test]
    fn nothing_that_ends_the_call_for_others_is_pressed() {
        let names = [
            "End",
            "End meeting",
            "End meeting for all",
            "End call for everyone",
            "End the call for everyone",
            "Besprechung beenden",
            "Close",
            "Decline",
            "Leave group",
            "Leave server",
            "Mute",
        ];
        for service in ["zoom", "teams", "discord", "whatsapp", "slack"] {
            assert_eq!(
                pressed(Some(service), &[place(1, None, &names)]),
                Err(Doubt::Nothing)
            );
        }
        assert_eq!(second_button("Leave", &[place(1, None, &names)]), None);
    }

    #[test]
    fn a_menu_that_leaves_a_chat_is_not_taken_for_the_call() {
        let mut chat = place(1, None, &["Mute", "Leave"]);
        chat.buttons[1].in_menu = true;
        assert_eq!(pressed(Some("teams"), &[chat]), Err(Doubt::Nothing));
        let mut ask = place(1, None, &["Leave", "Leave meeting"]);
        ask.buttons[1].in_menu = true;
        assert_eq!(second_button("Leave", &[ask]), Some((0, 1)));
    }

    #[test]
    fn the_button_teams_marks_is_found_in_a_language_nobody_listed() {
        let mut teams = place(1, None, &["Mikrofonas", "Išeiti"]);
        teams.buttons[1].id = "hangup-button".to_owned();
        assert_eq!(pressed(Some("teams"), &[teams]), Ok("Išeiti".to_owned()));
        let mut other = place(1, Some("https://example.com"), &["Išeiti"]);
        other.buttons[0].id = "hangup-button".to_owned();
        assert_eq!(pressed(None, &[other]), Err(Doubt::Nothing));
    }

    #[test]
    fn a_page_slate_does_not_know_needs_clear_words_and_a_microphone_beside_them() {
        let page = |names: &[&str]| [place(1, Some("https://calls.example.com/room"), names)];
        assert_eq!(
            pressed(None, &page(&["Mute microphone", "Leave meeting"])),
            Ok("Leave meeting".to_owned())
        );
        assert_eq!(
            pressed(None, &page(&["Leave meeting"])),
            Err(Doubt::Nothing)
        );
        assert_eq!(
            pressed(None, &page(&["Mute microphone", "Leave"])),
            Err(Doubt::Nothing)
        );
    }

    #[test]
    fn two_windows_with_a_leave_button_are_not_guessed_between() {
        let call = |window, shrunk| Place {
            shrunk,
            ..place(window, None, &["Mute", "Leave"])
        };
        assert_eq!(
            pressed(Some("teams"), &[call(1, false), call(2, false)]),
            Err(Doubt::Several)
        );
        assert_eq!(
            leave_button(Some("teams"), &[call(1, true), call(2, false)]),
            Ok((1, 1))
        );
        assert_eq!(leave_button(Some("teams"), &[call(1, true)]), Ok((0, 1)));
        assert_eq!(
            leave_button(Some("teams"), &[call(1, false), call(1, false)]),
            Ok((0, 1))
        );
    }

    #[test]
    fn a_question_after_the_press_is_answered_with_leaving_only() {
        let asks = [place(
            1,
            None,
            &["Leave", "End meeting for all", "Leave meeting"],
        )];
        assert_eq!(second_button("Leave", &asks), Some((0, 2)));
        let meet = [place(
            1,
            None,
            &[
                "Leave call",
                "End the call for everyone",
                "Just leave the call",
            ],
        )];
        assert_eq!(second_button("Leave call", &meet), Some((0, 2)));
    }
}
