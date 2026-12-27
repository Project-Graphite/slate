# Assistant

A Slate mod that understands what you say in your own words, does it, answers questions about your PC and asks back when something
is missing. It needs **Voice commands** in Slate with its speech model. `assistant/mod.json`, the built `slate-assistant.exe` and the
folder `models` make the mod's folder.

Everything runs on the processor of this PC. Nothing you say leaves it. The mod opens one connection to the internet, to download the language model for general questions, and only after you said yes to it.

## How it works

1. Slate turns speech into words. A sentence that is one of Slate's own voice commands is done by Slate at once.
2. Every other sentence goes to this mod while you still speak. One that is word for word among its examples is understood at once. For the others, a small model of sentence meanings (`words.gguf`) picks the likeliest of
   about 450 things to do and 220 things to ask, and a language model (`language.gguf`) chooses among them and takes the names,
   numbers and times out of the sentence. On a Ryzen desktop that takes about 0.1 seconds.
3. The mod reads from Slate how things are, does what was asked through Slate's own actions, and says what it did.

That language model only ever chooses from the list. Answers about the PC are sentences filled with what Slate reads, so it cannot make up a
temperature. It answers or acts only when the language model is sure and the sentence is like one of the examples. Otherwise it shows what
you may have meant.

4. A sentence that is none of these and asks for nothing to be done goes to a second, larger language model (`talk.gguf`), which answers in
   one or two sentences. It knows the last three questions, and the game and the state of the PC when the question is about those. It can do
   nothing: its words are only shown and read aloud, marked as from memory. A sum is worked out by the mod itself (`sums.rs`).

What it cannot do is among the things to ask: messages, shopping, files, text inside windows, frame rates, and the lights in the PC when no
mod brings keys for them. That way it says so instead of picking something else. `areas.json` sorts everything into the areas that “what can
you do” opens, and a test makes sure that nothing is left out.

What can be done and asked is in `src/conversation/tasks`, one line each, with the examples both models learned from. `src/slate.json`
lists the topics and actions of Slate, and a test compares the two.

## What it asks before

Anything that cannot be undone, is sent to somebody or ends your Windows session needs a yes, spoken or tapped. So does an undo that would do such a thing, such as deleting a note you have added to since. A device that is limited to
media or to looking cannot use it.

## What it keeps

In the mod's data folder: `learned.json`, what you chose under **No, I meant…**, `voice`, the voice you chose, and `silent`, when it was told only to
write. The widget **Assistant** lists what you taught it, to forget it, and under **My voice** its six voices and **No voice**. A sentence you correct is kept word for word, on
this PC, until you forget it there. Nothing else you say is kept.

## Memory

The two models that understand and the one that speaks are loaded when somebody first speaks to Slate, take about 700 MB and leave the memory ten minutes after the
last sentence. The one for general questions takes about 700 MB and leaves two minutes after the last of them. It is not part of the mod: it
is kept in the mod's data folder, so an update of the mod does not download it again, and **Delete the language model** in the list removes it.

## Its voice

A small speech model (`models/voice`) turns the answer into sound on the processor. The sound starts while the rest of the sentence is still being
made, so an answer is heard at once, and a new sentence of yours stops it.

## Building

`scripts/mods.ps1` builds the mod, downloads the files listed in `files.txt`, checks their SHA-256 and lets the mod learn its examples once, which
writes `models/views.bin`.

[NOTICE.md](NOTICE.md) lists the models and programs it is built from.
