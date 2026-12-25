# Privacy

[한국어](ko/privacy.md)

DuoCut has no sign-up and sends nothing to its makers. Your edits and settings are only on your own computer. What goes where when you connect an AI is in the table in the [README](../README.md#privacy).

## If you connect YouTube

DuoCut uses YouTube API Services. When you connect, the [YouTube Terms of Service](https://www.youtube.com/t/terms) apply, and what Google receives is covered by the [Google Privacy Policy](https://policies.google.com/privacy).

- **Permissions it asks for**: uploading videos to YouTube (`youtube.upload`) and seeing your channel's name (`youtube.readonly`). It does not ask for permission to delete or change videos.
- **What it reads**: the name and ID of the channel you connected. They are used only to show you which channel the video goes to.
- **What it sends**: when you press `Post` and confirm, the video and cover you chose, the title and description, and settings such as who can see it. They are sent to Google only.
- **What it keeps on this computer**: the channel name and ID and the Google client ID are in `youtube.json` in the data folder. The sign-in tokens and the client secret are in the macOS Keychain or the Windows Credential Manager. The app never sees your password.
- **The AI and the messenger** cannot upload to YouTube or see this information.

**Disconnecting**: press `Settings > YouTube > Disconnect`, and the app asks Google to withdraw the permission and deletes the tokens and the channel name from this computer at once. You can also disconnect on [your Google Account's connections page](https://myaccount.google.com/connections). Videos you have already uploaded stay on YouTube.

## If you connect Instagram

- **Permissions it asks for**: posting reels (`instagram_content_publish`), and seeing the names of the accounts and Pages needed for that (`instagram_basic`, `pages_show_list`, `pages_read_engagement`). It does not look at messages or comments.
- **What it sends**: when you press `Post` and confirm, the video and description you chose, the moment to use as the cover, and the settings. They are sent to Meta only, and the [Meta Privacy Policy](https://www.facebook.com/privacy/policy/) applies.
- **What it keeps on this computer**: the account name and ID and the Meta app ID are in `instagram.json` in the data folder. The token and the app secret are in the macOS Keychain or the Windows Credential Manager.
- **Disconnecting**: press `Settings > Instagram > Disconnect`, and the app asks Meta to withdraw the permission and deletes what it kept on this computer at once.

The app sends nothing to TikTok.

If you have a question, please leave it in an [issue](https://github.com/jabiuscom/duocut/issues). Do not write anything personal there.
