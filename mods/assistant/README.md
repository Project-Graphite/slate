# Assistant

A Slate mod that understands what you say in your own words, does it, answers questions about your PC and asks back when something
is missing. It needs **Voice commands** in Slate with its speech model. `assistant/mod.json`, the built `slate-assistant.exe` and the
folder `models` make the mod's folder.

Everything runs on the processor of this PC. Nothing you say leaves it, and the mod opens no connection to the internet.

## How it works

1. Slate turns speech into words. A sentence that is one of Slate's own voice commands is done by Slate at once.
2. Every other sentence goes to this mod while you still speak. A small model of sentence meanings (`words.gguf`) picks the likeliest of
   about 540 things to do and 220 things to ask, and a language model (`language.gguf`) chooses among them and takes the names,
   numbers and times out of the sentence. On a Ryzen desktop that takes about 0.1 seconds.
3. The mod reads from Slate how things are, does what was asked through Slate's own actions, and says what it did.

The language model only ever chooses from that list. It writes no answers of its own: they are sentences filled with what Slate reads, so it
cannot make up a temperature. When it is not sure, it shows what you may have meant.

What can be done and asked is in `src/conversation/tasks`, one line each, with the examples both models learned from. `src/slate.json`
lists the topics and actions of Slate, and a test compares the two.

## What it asks before

Anything that cannot be undone, is sent to somebody or ends your Windows session needs a yes, spoken or tapped. So does an undo that would do such a thing, such as unlocking a door. A device that is limited to
media or to looking cannot use it.

## What it keeps

In the mod's data folder: `learned.json`, what you chose under **No, I meant…**, and `silent`, when it was told only to write. The widget
**Assistant** lists what you taught it, to forget it, and has the switch for reading aloud. A sentence you correct is kept word for word, on
this PC, until you forget it there. Nothing else you say is kept.

## Memory

The two models are loaded when somebody first speaks to Slate, and leave the memory ten minutes after the last sentence.

## Building

`scripts/mods.ps1` builds the mod, downloads the files listed in `files.txt`, checks their SHA-256 and lets the mod learn its examples once, which
writes `models/views.bin`.

[NOTICE.md](NOTICE.md) lists the models and programs it is built from.
