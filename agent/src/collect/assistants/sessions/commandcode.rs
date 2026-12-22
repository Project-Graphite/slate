use super::files::{self, Cache, millis};
use super::home::Home;
use super::{BUSY, Session, State, WINDOW, text};

pub fn read(cache: &mut Cache, home: &Home, now: u64) -> Vec<Session> {
    let projects = home.path.join(r".commandcode\projects");
    let logs = cache.listed(&projects, now, WINDOW, || {
        files::under(&projects, 2)
            .into_iter()
            .filter(|path| {
                let name = files::name(path);
                name.ends_with(".jsonl") && !name.ends_with(".checkpoints.jsonl")
            })
            .collect()
    });
    logs.iter()
        .filter_map(|log| {
            let written = files::fresh(log, now, WINDOW)?.at;
            let header = files::first_line(log).filter(|header| header["type"] == "session")?;
            let meta = files::json(&log.with_extension("meta.json")).unwrap_or_default();
            let session = Session {
                provider: "commandcode",
                id: text(&header["id"]).unwrap_or_else(|| files::stem(log).to_owned()),
                title: text(&meta["title"]),
                folder: text(&header["cwd"]),
                state: State::Working,
                at: written,
                since: millis(&header["timestamp"]),
                ..Session::default()
            };
            Some(session.quiet_after(now, BUSY))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collect::assistants::sessions::files::made_up::Folder;
    use crate::server::now_ms;

    #[test]
    fn the_header_and_the_meta_file_describe_the_session() {
        let folder = Folder::new("commandcode");
        folder.write(
            r".commandcode\projects\p\c1.jsonl",
            "{\"type\":\"session\",\"id\":\"c1\",\"cwd\":\"/w/c\",\"timestamp\":\"2026-12-22T00:00:00Z\"}\n",
        );
        folder.write(r".commandcode\projects\p\c1.meta.json", r#"{"title":"T"}"#);
        folder.write(r".commandcode\projects\p\c1.checkpoints.jsonl", "{}\n");
        let found = read(&mut Cache::default(), &Home::made_up(&folder.0), now_ms());
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title.as_deref(), Some("T"));
        assert_eq!(found[0].state, State::Working);
    }
}
