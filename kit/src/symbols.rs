//! Line icons for apps: symbols from Windows' own icon font, and which app
//! gets which one by its name.

/// Name, character, and the words in an app's name that it stands for. Names
/// are kept in the settings, so they stay as they are.
pub const ALL: [(&str, &str, &str); 88] = [
    ("Globe", "\u{E774}", "brave chrome firefox msedge edge browser opera vivaldi arc zen librewolf tor chromium waterfox"),
    ("Terminal", "\u{E756}", "script terminal cmd powershell pwsh wezterm alacritty warp putty console bash wt windowsterminal"),
    ("Open folder", "\u{E838}", "satchel"),
    ("Folder", "\u{E8B7}", "explorer files totalcmd commander filezilla winscp"),
    ("Book", "\u{E82D}", "grimoire obsidian kindle calibre notion"),
    ("Library", "\u{E8F1}", "logos zotero bible verbum"),
    ("Code", "\u{E943}", "rider rider64 code cursor windsurf zed idea64 intellij pycharm pycharm64 webstorm webstorm64 clion clion64 rustrover devenv studio64 sublime vscodium neovim nvim visualstudio visual"),
    ("Speech bubble", "\u{E8BD}", "discord whatsapp telegram signal messenger chat vesktop"),
    ("Speech bubbles", "\u{E8F2}", "slack teams msteams ms-teams element zulip mattermost"),
    ("Gamepad", "\u{E7FC}", "steam xbox xboxpcapp gog galaxyclient playnite heroic retroarch battlenet ubisoftconnect"),
    ("Shopping bag", "\u{E719}", "epic epicgameslauncher store microsoftstore"),
    ("Film", "\u{E8B2}", "resolve davinci premiere capcut kdenlive shotcut vegas netflix plex jellyfin"),
    ("Video camera", "\u{E714}", "obs obs64 zoom streamlabs webex meet"),
    ("Play", "\u{E786}", "vlc mpv youtube mediaplayer mpc-hc mpc-hc64 potplayer potplayermini64 stremio"),
    ("Branches", "\u{F003}", "diversion git github gitkraken fork sourcetree gitextensions smartgit perforce p4v tortoisegit"),
    ("Cube", "\u{F158}", "unreal unrealeditor ue4editor unity unityhub blender maya 3dsmax houdini cinema godot fusion360 freecad docker"),
    ("Robot", "\u{E99A}", "claude chatgpt copilot ollama gemini perplexity"),
    ("Lightning", "\u{E945}", "winamp afterburner msiafterburner"),
    ("Music", "\u{E8D6}", "spotify music itunes tidal foobar2000 deezer musicbee cider applemusic"),
    ("Headphones", "\u{E7F6}", "audible soundcloud podcasts ableton reaper flstudio fl64 audacity"),
    ("Microphone", "\u{E720}", "voicemeeter recorder soundrecorder teamspeak mumble"),
    ("Speaker", "\u{E767}", "sonar mixer equalizer peace"),
    ("Mail", "\u{E715}", "outlook olk mail thunderbird gmail protonmail hxoutlook"),
    ("Calendar", "\u{E787}", "calendar"),
    ("Paint brush", "\u{E771}", "photoshop krita paint mspaint paintdotnet clipstudiopaint substance aseprite"),
    ("Palette", "\u{E790}", "illustrator figma inkscape canva affinity indesign"),
    ("Pictures", "\u{E8B9}", "photos gimp lightroom irfanview xnview imageglass"),
    ("Camera", "\u{E722}", "camera sharex snippingtool snagit greenshot lightshot"),
    ("Pencil", "\u{E70F}", "notepad notepad++ winword word scrivener wordpad"),
    ("Page", "\u{E8A5}", "acrobat acrord32 sumatrapdf foxit writer pdf"),
    ("Note", "\u{E70B}", "onenote stickynotes sticky notes evernote joplin"),
    ("Table", "\u{E80A}", "excel calc airtable"),
    ("Chart", "\u{E9D2}", "powerbi pbidesktop tableau powerpnt powerpoint grafana"),
    ("List", "\u{E8FD}", "todoist todo ticktick trello linear jira"),
    ("Pulse", "\u{E9D9}", "taskmgr processhacker systeminformer hwinfo hwinfo64 hwmonitor"),
    ("Calculator", "\u{E8EF}", "calculator calculatorapp"),
    ("Gear", "\u{E713}", "settings systemsettings control"),
    ("Gears", "\u{E9F5}", "services mmc autohotkey regedit"),
    ("Wrench", "\u{E90F}", "ccleaner rufus wiztree revo"),
    ("Chip", "\u{E950}", "cpuz cpu-z gpuz gpu-z nvidia geforce adrenalin radeonsoftware"),
    ("Database", "\u{EE94}", "ssms mysqlworkbench dbeaver datagrip datagrip64 heidisql pgadmin4 azuredatastudio mongodb compass"),
    ("Server", "\u{E968}", "mstsc anydesk teamviewer parsec moonlight rustdesk remote"),
    ("Layers", "\u{E81E}", "vmware virtualbox hyperv virtmgmt"),
    ("Cloud", "\u{E753}", "onedrive dropbox googledrivefs nextcloud icloud mega"),
    ("Download", "\u{E896}", "qbittorrent deluge transmission utorrent jdownloader2"),
    ("Lock", "\u{E72E}", "bitwarden keepass keepassxc protonpass"),
    ("Key", "\u{E8D7}", "1password lastpass authenticator"),
    ("Shield", "\u{EA18}", "defender malwarebytes securityhealth nordvpn protonvpn mullvad wireguard tailscale"),
    ("Archive", "\u{E7B8}", "7zip 7zfm winrar peazip nanazip"),
    ("Search", "\u{E721}", "everything listary"),
    ("Map", "\u{E707}", "maps earth"),
    ("Clock", "\u{E823}", "clock alarms time"),
    ("Sun", "\u{E706}", "weather"),
    ("Phone", "\u{E8EA}", "phonelink phoneexperiencehost scrcpy"),
    ("Newspaper", "\u{E8A1}", "news feedly"),
    ("Speed", "\u{EC4A}", "fancontrol crystaldiskmark speedtest"),
    ("Drive", "\u{EDA2}", "crystaldiskinfo diskmgmt"),
    ("Printer", "\u{E749}", "bambu bambu-studio prusaslicer orcaslicer orca-slicer cura printer"),
    ("Keyboard", "\u{E765}", "via vial qmk icue logi lghub synapse razer"),
    ("Tiles", "\u{E8A9}", ""),
    ("Earth", "\u{E909}", ""),
    ("Star", "\u{E734}", ""),
    ("Heart", "\u{EB51}", ""),
    ("Home", "\u{E80F}", ""),
    ("Flag", "\u{E7C1}", ""),
    ("Puzzle", "\u{EA86}", ""),
    ("Light bulb", "\u{EA80}", ""),
    ("Bug", "\u{EBE8}", ""),
    ("Graduation cap", "\u{E7BE}", ""),
    ("Shopping cart", "\u{E7BF}", ""),
    ("Game console", "\u{E967}", ""),
    ("Grid", "\u{E809}", ""),
    ("Memory", "\u{E964}", ""),
    ("Call", "\u{E717}", ""),
    ("Person", "\u{E77B}", ""),
    ("People", "\u{E716}", ""),
    ("Contact card", "\u{E8D4}", ""),
    ("Screen", "\u{E7F4}", ""),
    ("Laptop", "\u{E7F8}", ""),
    ("Car", "\u{E804}", ""),
    ("Plane", "\u{E709}", ""),
    ("Scissors", "\u{E8C6}", ""),
    ("Wi-Fi", "\u{E701}", ""),
    ("Bluetooth", "\u{E702}", ""),
    ("Health", "\u{E95E}", ""),
    ("Magic box", "\u{F133}", ""),
    ("Fingerprint", "\u{E928}", ""),
    ("Smile", "\u{E76E}", ""),
];

pub fn by_name(name: &str) -> Option<&'static str> {
    ALL.iter().find(|s| s.0 == name).map(|s| s.1)
}

/// The symbol for an app, by its name or that of its program. Whole words
/// only, so "Decoder" isn't code. The first word that means something counts:
/// "Discord Music" is a chat.
pub fn find(app: &str) -> Option<&'static str> {
    let low = app.to_lowercase();
    let of = |w: &str| ALL.iter().find(|s| s.2.split(' ').any(|x| x == w && !w.is_empty())).map(|s| s.1);
    // "Visual Studio" and "Epic Games Launcher" as one word.
    let whole: String = low.chars().filter(|c| c.is_alphanumeric()).collect();
    of(&low).or_else(|| of(&whole)).or_else(|| low.split(|c: char| !(c.is_alphanumeric() || c == '+' || c == '-')).find_map(of))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_get_the_right_symbol() {
        let of = |app| find(app).and_then(|g| ALL.iter().find(|s| s.1 == g)).map(|s| s.0);
        for (app, name) in [("Brave", "Globe"), ("DaVinci Resolve", "Film"), ("Diversion Desktop", "Branches"), ("Epic Games Launcher", "Shopping bag"), ("File Explorer", "Folder"), ("Steam (2)", "Gamepad"), ("rider64", "Code"), ("Visual Studio Code", "Code"), ("Visual Studio 2022", "Code"), ("Notepad++", "Pencil"), ("script", "Terminal"), ("UnrealEditor", "Cube"), ("Claude", "Robot")] {
            assert_eq!(of(app), Some(name), "{app}");
        }
        assert_eq!((of("Decoder"), of("Wordle"), of("")), (None, None, None));
    }

    #[test]
    fn nothing_is_there_twice() {
        for (i, a) in ALL.iter().enumerate() {
            for b in &ALL[i + 1..] {
                assert!(a.0 != b.0 && a.1 != b.1, "{} and {}", a.0, b.0);
                assert!(!a.2.split_whitespace().any(|w| b.2.split_whitespace().any(|x| x == w)), "a word of {} is also in {}", a.0, b.0);
            }
        }
    }
}
