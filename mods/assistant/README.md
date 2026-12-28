# Assistant

Ask about your PC or give instructions in your own words. Enable **Voice commands** in Slate and download its speech model first.

To package the mod, include `assistant/mod.json`, `slate-assistant.exe` and the `models` folder.

The Assistant processes speech locally on your PC’s CPU. It doesn’t send your speech to an online service. It connects to the internet only with your permission to download the optional model for general questions.

## How it works

1. Slate transcribes your speech and runs matching built-in voice commands immediately.
2. The Assistant checks other requests against its examples. For an unfamiliar phrase, `words.gguf` finds likely matches and `language.gguf` selects one and extracts names, numbers and times.
3. The Assistant checks Slate’s current readings, runs the selected action through Slate and reports the result.

   For PC questions, the Assistant fills in answers using Slate’s readings. If the match is uncertain, it suggests alternatives.

4. The optional `talk.gguf` model answers general questions. It can use the last three questions and relevant game or PC details. Answers are marked as coming from memory and can be wrong. This model can’t run actions. The mod calculates arithmetic locally (`sums.rs`).

Say “what can you do” to browse supported requests. `areas.json` groups them by topic. A test checks that every request appears in a group.

`src/conversation/tasks` lists requests and examples. A test checks them against the Slate topics and actions in `src/slate.json`.

## Permissions and confirmation

The Assistant requires full device access. Confirm by voice or tap before it takes an irreversible action, sends something to another person or ends your Windows session. The same checks apply to undoing an action, such as deleting a note you’ve edited.

## What it keeps

When you choose **No, I meant…**, the Assistant saves the exact phrase and your correction in `learned.json` on the PC. Remove saved corrections in the **Assistant** widget. The mod saves no other speech history.

Under **My voice**, choose one of six voices or **No voice**. The mod stores your choice in `voice` and uses `silent` for text-only replies.

## Memory

The models for understanding speech and reading answers use about 700 MB of memory. Slate unloads them after about ten minutes of inactivity.

The optional model for general questions uses about 700 MB more and unloads after about two idle minutes. Its download stays in the mod’s data folder across updates. Choose **Delete the language model** to remove it.

## Spoken answers

The speech model (`models/voice`) starts reading while it generates the rest of the audio. Speak again to interrupt it.

## Building

`scripts/mods.ps1` builds the mod, downloads the files in `files.txt` and checks their SHA-256 checksums. It processes the examples once and saves the result in `models/views.bin`.

[NOTICE.md](NOTICE.md) lists the models and software the Assistant uses.
