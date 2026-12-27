# Security

- Slate uses TLS 1.3 or 1.2. Compare both pairing codes to verify the connection. Your device pins the PC’s certificate during pairing.
- The PC accepts control requests only from paired devices on the local network. It stores a hash of each token and protects its key with Windows data protection. Android Keystore protects the device token.
- Pair only devices you trust and forget unused devices. Unless restricted, a paired device can control the mouse and keyboard, open apps and links, read the clipboard, view and close windows and use installed mods.
- Window previews go only to the paired device viewing them. Neither device saves them, and added mods can’t request them.
- Added mods run with your Windows account permissions. **More mods** lists mods from this repository. Install other mods only from authors you trust.
- **Recent** and **Likely next** use four weeks of active app history by hour in `recent.json`. The PC also reads last launch times from Windows. Paired devices can see last use times. Slate stores no window titles or web pages in this history. Disable **Recent apps** under **Mods** to erase it and stop collection.
- Slate stores snippets as plain text in `config.json`.
- For missing game covers, Slate searches the Steam store by Steam ID or by name for other games. It looks up new Microsoft Store apps by ID in the public catalogue for their names. The PC fetches Spotify queue and list covers from Spotify’s servers.
- Your device opens `steamcommunity.com` only when you request game guides. For non-Steam games, the PC first asks the Steam store for the game ID.
- Slate sends download names only to paired devices. It excludes them from logs and blocks added mods from reading them.

Voice, the extra screen and each window preview use separate connections with the same pairing and encryption. Voice stops when Slate leaves the foreground.
