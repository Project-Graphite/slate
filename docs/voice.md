# Voice commands

Hold **Win + `` ` ``** or the **Voice commands** widget, say “volume 30” or “open Chrome”, then release. Pause between commands while holding. Say “help” for the list.

First, download the speech model (about 530 MB) under **Automations** > **Voice** on the PC. Slate uses the Android device’s microphone, even when you start a command from the PC.

- **Listening limits.** After a tap, Slate stops after a command, 6 seconds of silence or 15 seconds of speech or noise. A follow-up question allows up to 12 seconds to reply. A command session lasts up to 30 seconds. Release a held shortcut to stop.
- **A keyword** is optional and off by default. Set it under **Voice** on the PC or **Voice commands** on Android. Start with the keyword, as in “slate, open Slack”, or say it and wait for the microphone indicator. Only “hey” or “okay” can come first.
  With a keyword enabled, the device microphone stays on while Slate is visible. Android shows a green dot. Loud speech or music can mask the keyword.
- **Tap to speak.** Tap the widget or dock microphone, or press the shortcut once. A key, a Senses knock or a rule can also start listening.
- **Dictation** types into the active window. Hold **Win + Shift + `` ` ``**, press it once to start and again to stop, use **Voice typing** or say “dictate”. Say “new line”, “new paragraph”, “scratch that” or “stop dictating”. Dictation stops automatically after 30 seconds of silence.
- **Your names and words.** Add spellings under **Voice** on the PC, **Your words** during dictation or **Voice commands** > **Voice typing** on Android. Tap a misheard word to correct it. If it still comes out wrong, open the entry and say it three times.
- **Shortcuts.** Windows Terminal also uses Win + `` ` ``. The first app to start gets the shortcut. If it’s taken, change it under **Automations** > **Voice** on the PC.
- **Command phrases.** Open **Voice** under **Automations** on the PC or **Voice commands** on Android. Enable or disable a command, or enter one phrase per line.
- **Your own commands** can run one or more actions and ask for confirmation. Choose **Add an action**. For variable input, use `{number}`, `{time}`, `{clock}`, `{text}`, `{app}`, `{page}`, `{game}` or `{routine}`. “search recipes for {text}” can open a link containing `{text}`.
- **Status.** A microphone means Slate is listening. A tick confirms the action.
- **Confirmation.** Slate asks before sleep, restart or shutdown. If a command is unclear, choose a suggested match or create a command.
- **App volume** drops temporarily while you speak unless you disable this option. Recording apps and calls keep their volume.
- **Try it without speaking** runs the command you type on the PC.

English speech recognition works offline after setup. Audio travels over the encrypted connection to your PC for processing. Slate doesn’t save the audio or forward it.

The PC keeps the last 20 transcriptions in memory until Slate closes and the last six dictated sentences for ten minutes. Neither history is written to disk. Uninstalling Slate removes the speech model.

The model is [Cohere Transcribe 2.0 nano](https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf), run by [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp).

## Assistant

Add **Assistant** under [More mods](pc.md#more-mods) to use natural speech with Voice commands.

- **Say it your way.** Try “wake me at half past six on weekdays”.
- **General questions.** Slate offers a 700 MB download the first time you ask. Answers are generated offline and can be wrong. “Look it up” opens your question in your PC’s browser. Arithmetic is calculated locally.
- **Ask about your PC.** Try “which device needs charging”. In the **Assistant** widget, open **My voice** to choose one of six voices or **No voice**.
- **Follow up.** Listening stops after each answer. Start again within two minutes to say “make that two hours” or “undo that”. If the Assistant asks a question, it waits for your reply.
- **Correct a command.** Select **Undo** when available or **No, I meant…** to teach Slate a phrase. Remove saved corrections in the Assistant widget.
- **Help.** Say “what can you do” or ask about a specific app, such as “what can you do with Discord”.

The Assistant uses Slate’s readings for PC questions. It asks before irreversible actions, sending anything to someone else or ending your Windows session. Processing runs locally on the PC. [Its README](../mods/assistant/README.md) covers saved corrections, permissions and memory use.
