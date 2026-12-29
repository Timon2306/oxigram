//! Renders the main window offscreen to PNG files, to check the layout at a
//! given window size without a screen. Run by hand:
//! `OXIGRAM_SHOT_DIR=some/folder cargo test -p oxigram-native layout_shot -- --ignored`

use std::rc::Rc;

use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType, Rgb565Pixel};
use slint::platform::{Platform, PlatformError, WindowAdapter};
use slint::{ComponentHandle, ModelRc, VecModel};

use crate::{AppWindow, DialogItem, ProfileLine};

struct Offscreen(Rc<MinimalSoftwareWindow>);

impl Platform for Offscreen {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, PlatformError> {
        Ok(self.0.clone())
    }
}

fn save(window: &MinimalSoftwareWindow, width: u32, height: u32, path: &std::path::Path) {
    let mut buffer = vec![Rgb565Pixel(0); (width * height) as usize];
    window.request_redraw();
    window.draw_if_needed(|renderer| {
        renderer.render(&mut buffer, width as usize);
    });
    let mut image = image::RgbImage::new(width, height);
    for (pixel, px) in image.pixels_mut().zip(&buffer) {
        let v = px.0;
        let r = ((v >> 11) & 0x1f) as u8;
        let g = ((v >> 5) & 0x3f) as u8;
        let b = (v & 0x1f) as u8;
        *pixel = image::Rgb([r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2]);
    }
    image.save(path).unwrap();
}

#[test]
#[ignore]
fn layout_shot() {
    let Ok(dir) = std::env::var("OXIGRAM_SHOT_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).unwrap();
    let ui = AppWindow::new().unwrap();
    ui.set_stage("ready".into());
    let dialogs: Vec<DialogItem> = (0..14)
        .map(|i| DialogItem {
            title: format!("Чат {i} 🇩🇪🇫🇷 с длинным названием").into(),
            initial: "Ч".into(),
            preview: "Последнее сообщение в этом чате, довольно длинное, чтобы обрезаться".into(),
            time: "12:34".into(),
            unread: if i % 3 == 0 { 5 } else { 0 },
            kind: "channel".into(),
            active: i == 2,
            ..Default::default()
        })
        .collect();
    ui.set_dialogs(ModelRc::new(VecModel::from(dialogs)));
    ui.set_chat_open(true);
    ui.set_chat_title("Канал 🇷🇺🇺🇦🇰🇿🏴󠁧󠁢󠁥󠁮󠁧󠁿 с длинным названием 😀".into());
    let lines = vec![
        ProfileLine {
            kind: "bio".into(),
            value: "Описание канала: https://example.com/a/very/long/link/without/any/spaces/that/goes/on/and/on/and/on/forever".into(),
            label: "Описание".into(),
        },
        ProfileLine { kind: "username".into(), value: "@channel_name".into(), label: "Ссылка".into() },
    ];
    ui.set_info_lines(ModelRc::new(VecModel::from(lines)));
    let messages: Vec<crate::MessageItem> = (0..4)
        .map(|i| crate::MessageItem {
            id: i,
            text: "Пост канала с довольно длинным текстом, чтобы он переносился на несколько строк и занимал ширину колонки целиком. https://example.com/very/long/link/without/spaces/at/all/that/goes/on/and/on".into(),
            time: "12:00".into(),
            wide: i % 2 == 0,
            outgoing: i == 3,
            multiline: true,
            tail: true,
            media: if i == 5 { "Фото".into() } else { "".into() },
            linked: i == 1,
            buttons: if i == 2 {
                let key = |text: &str, link: bool, row: i32, col: i32| crate::KeyButton { text: text.into(), link, row, col };
                ModelRc::new(VecModel::from(vec![
                    crate::ButtonRow { items: ModelRc::new(VecModel::from(vec![key("Купить", false, 0, 0), key("Сайт", true, 0, 1)])) },
                    crate::ButtonRow { items: ModelRc::new(VecModel::from(vec![key("Подробнее о магазине", false, 1, 0)])) },
                ]))
            } else {
                Default::default()
            },
            reply: i >= 2,
            reply_who: if i == 3 { "Вы".into() } else { "Иван Петров".into() },
            reply_text: "Текст сообщения, на которое ответили, длинный, чтобы обрезаться в одну строку".into(),
            rich: if i == 1 {
                let text = "Ссылки: example.com/page и скрытая ссылка, @durov, #новости 😀\n\n  Вторая строка (1. не список) *не жирный*";
                let entities = [
                    oxigram_core::store::chats::Entity { kind: "url".into(), offset: 8, length: 16, target: None },
                    oxigram_core::store::chats::Entity {
                        kind: "textUrl".into(),
                        offset: 27,
                        length: 14,
                        target: Some("https://x.org".into()),
                    },
                    oxigram_core::store::chats::Entity { kind: "mention".into(), offset: 43, length: 6, target: None },
                    oxigram_core::store::chats::Entity { kind: "hashtag".into(), offset: 51, length: 8, target: None },
                ];
                slint::StyledText::from_markdown(&crate::links::markdown(text, &entities).unwrap()).unwrap()
            } else {
                Default::default()
            },
            media_w: if i == 5 { 600.0 } else { 0.0 },
            media_h: if i == 5 { 400.0 } else { 0.0 },
            files: if i >= 2 {
                ModelRc::new(VecModel::from(
                    (0..3)
                        .map(|state| crate::FileItem {
                            id: i,
                            name: format!("Отчёт за квартал номер {state} с длинным именем.pdf").into(),
                            ext: "PDF".into(),
                            size: if state == 1 { "0,4 МБ из 1,2 МБ".into() } else { "1,2 МБ".into() },
                            state,
                            progress: 0.33,
                        })
                        .collect::<Vec<_>>(),
                ))
            } else {
                Default::default()
            },
            ..Default::default()
        })
        .collect();
    ui.set_messages(ModelRc::new(VecModel::from(messages)));
    ui.set_info_title("Канал".into());
    for (width, height) in [(1690u32, 900u32), (1352, 800), (1170, 800), (1100, 800), (900, 700)] {
        window.set_size(slint::PhysicalSize::new(width, height));
        ui.show().unwrap();
        for open in [false, true] {
            ui.set_info_open(open);
            save(&window, width, height, &dir.join(format!("shot-{width}-{}.png", if open { "info" } else { "plain" })));
        }
    }
    // The proxy window, with a server and with the WebSocket bypass.
    window.set_size(slint::PhysicalSize::new(1100, 800));
    ui.set_info_open(false);
    ui.set_proxy_open(true);
    ui.set_proxy_enabled(true);
    for kind in ["socks5", "websocket"] {
        ui.set_proxy_kind(kind.into());
        save(&window, 1100, 800, &dir.join(format!("shot-proxy-{kind}.png")));
    }
    // A newer version: the badge, then "О программе" while downloading.
    ui.set_proxy_open(false);
    ui.set_update_version("0.3.1".into());
    save(&window, 1100, 800, &dir.join("shot-update-badge.png"));
    ui.set_version("0.3.0".into());
    ui.set_update_busy(true);
    ui.set_update_progress(0.4);
    ui.set_update_status("Скачивание… 2,8 МБ из 7,1 МБ".into());
    ui.set_settings_page("about".into());
    ui.set_settings_open(true);
    save(&window, 1100, 800, &dir.join("shot-update-about.png"));
    // "Код-пароль", off and on.
    ui.set_settings_page("passcode".into());
    ui.set_auto_lock_text("через 1 ч".into());
    for on in [false, true] {
        ui.set_passcode_on(on);
        save(&window, 1100, 800, &dir.join(format!("shot-passcode-{on}.png")));
    }
    // The lock screen.
    ui.set_settings_open(false);
    ui.set_stage("locked".into());
    ui.set_error("Неверный код-пароль".into());
    save(&window, 1100, 800, &dir.join("shot-locked.png"));

    // Sign-in: the code step, the QR step.
    ui.set_stage("code".into());
    ui.set_code_hint("The code was sent to the Telegram app on your other device (+380 67 123 45 67): look in the chat with Telegram.".into());
    ui.set_resend_text("Send the code by SMS (0:42)".into());
    save(&window, 1100, 800, &dir.join("shot-code.png"));
    let (path, size) = oxigram_core::login::qr_path("tg://login?token=AQIDBAUGBwgJCgsMDQ4PEBESExQVFhcYGRobHB0eHyA").unwrap();
    ui.set_qr_path(path.into());
    ui.set_qr_size(size);
    ui.set_stage("qr".into());
    save(&window, 1100, 800, &dir.join("shot-qr.png"));

    // Each language: the chat with the profile, the general settings, the
    // phone step with the country list.
    ui.set_error("".into());
    for code in ["en", "ru", "uk"] {
        crate::i18n::set_language(code);
        ui.set_stage("ready".into());
        ui.set_info_open(true);
        save(&window, 1100, 800, &dir.join(format!("shot-lang-{code}-chat.png")));
        ui.set_info_open(false);
        ui.set_settings_page("general".into());
        ui.set_settings_open(true);
        save(&window, 1100, 800, &dir.join(format!("shot-lang-{code}-settings.png")));
        ui.set_settings_page("main".into());
        save(&window, 1100, 800, &dir.join(format!("shot-lang-{code}-settings-main.png")));
        ui.set_settings_open(false);
        ui.set_stage("phone".into());
        crate::phone::set_country(&ui, crate::countries::by_iso("UA"));
        save(&window, 1100, 800, &dir.join(format!("shot-lang-{code}-phone.png")));
        let items: Vec<crate::CountryItem> = crate::countries::all()
            .iter()
            .take(12)
            .map(|c| crate::CountryItem {
                flag: crate::countries::flag(c.iso).into(),
                name: oxigram_core::i18n::tr(c.name).into(),
                dial: format!("+{}", c.dial).into(),
            })
            .collect();
        ui.set_country_items(ModelRc::new(VecModel::from(items)));
        ui.set_country_open(true);
        save(&window, 1100, 800, &dir.join(format!("shot-lang-{code}-countries.png")));
        ui.set_country_open(false);
    }
}

#[test]
#[ignore]
fn readme_shot() {
    let Ok(dir) = std::env::var("OXIGRAM_SHOT_DIR") else { return };
    let path = std::path::PathBuf::from(dir).join("screenshot.png");
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Offscreen(window.clone()))).unwrap();
    crate::i18n::set_language("en");
    let ui = AppWindow::new().unwrap();
    crate::i18n::set_language("en");
    ui.set_stage("ready".into());
    ui.set_folder_tabs(ModelRc::new(VecModel::from(vec![
        crate::FolderTab { title: "All Chats".into(), unread: 0, on: true },
        crate::FolderTab { title: "Work".into(), unread: 3, on: false },
        crate::FolderTab { title: "Channels".into(), unread: 12, on: false },
    ])));
    ui.set_archived_count(18);
    ui.set_archived_label("18 chats".into());
    let ver = env!("CARGO_PKG_VERSION");
    let news_preview = format!("v{ver} is live with rich formatting");
    let dialogs = vec![
        ("Oxigram News", "O", news_preview.as_str(), "14:20", 0, true, false, 1i64),
        ("Rust Devs", "R", "Anyone tried Slint 1.19 yet?", "14:05", 5, false, true, 2),
        ("Alex", "A", "Sent the release build", "13:48", 0, false, false, 3),
        ("Design Chat", "D", "Those rounded rows look crisp", "12:11", 2, false, false, 4),
        ("Linux Corner", "L", "AppImage runs cleanly across distros!", "11:30", 0, false, true, 5),
        ("Notes", "N", "Remember to check issue #49", "Yesterday", 0, false, false, 6),
        ("BotFather", "B", "/setcommands updated", "Mon", 0, false, false, 7),
    ]
    .into_iter()
    .map(|(title, initial, preview, time, unread, active, online, id)| DialogItem {
        title: title.into(),
        initial: initial.into(),
        preview: preview.into(),
        time: time.into(),
        unread,
        color: crate::format::avatar_color(id),
        active,
        online,
        pinned: id == 1,
        ..Default::default()
    })
    .collect::<Vec<_>>();
    ui.set_dialogs(ModelRc::new(VecModel::from(dialogs)));
    ui.set_chat_open(true);
    ui.set_chat_title("Oxigram News".into());
    ui.set_chat_initial("O".into());
    ui.set_chat_color(crate::format::avatar_color(1));
    ui.set_chat_subtitle("1.2K subscribers".into());
    ui.set_chat_can_post(true);
    ui.set_update_version(ver.into());
    ui.set_update_level("major".into());

    let intro = "Welcome to Oxigram — native Rust & Slint client.\nSupports bold, underline, inline code, and quotes:\n~15 MB RAM with zero Electron or WebView.\nDetails at github.com/Timon2306/oxigram";
    let span = |kind: &str, needle: &str, target: Option<&str>| {
        let byte_start = intro.find(needle).unwrap();
        let offset = intro[..byte_start].encode_utf16().count() as i32;
        let length = needle.encode_utf16().count() as i32;
        oxigram_core::store::chats::Entity {
            kind: kind.into(),
            offset,
            length,
            target: target.map(Into::into),
        }
    };
    let intro_entities = [
        span("bold", "bold", None),
        span("underline", "underline", None),
        span("code", "inline code", None),
        span("quote", "~15 MB RAM with zero Electron or WebView.", None),
        span("url", "github.com/Timon2306/oxigram", None),
    ];
    let intro_rich = slint::StyledText::from_markdown(&crate::links::markdown(intro, &intro_entities).unwrap()).unwrap();
    let msgs = vec![
        crate::MessageItem {
            id: 1,
            text: intro.into(),
            rich: intro_rich,
            linked: true,
            multiline: true,
            wide: true,
            tail: true,
            time: "14:18".into(),
            buttons: ModelRc::new(VecModel::from(vec![
                crate::ButtonRow {
                    items: ModelRc::new(VecModel::from(vec![
                        crate::KeyButton { text: "Releases".into(), link: true, row: 0, col: 0 },
                        crate::KeyButton { text: "Source".into(), link: true, row: 0, col: 1 },
                    ])),
                },
            ])),
            ..Default::default()
        },
        crate::MessageItem {
            id: 2,
            text: "Clean and tiny. Just tested on Windows & Linux — runs great!".into(),
            outgoing: true,
            reply: true,
            reply_who: "Oxigram News".into(),
            reply_text: "Welcome to Oxigram — native Rust & Slint client.".into(),
            ticks: 2,
            tail: true,
            multiline: true,
            time: "14:20".into(),
            ..Default::default()
        },
        crate::MessageItem {
            id: 3,
            text: "Here is the changelog summary:".into(),
            wide: false,
            tail: true,
            time: "14:20".into(),
            files: ModelRc::new(VecModel::from(vec![crate::FileItem {
                id: 3,
                name: format!("oxigram-v{ver}-notes.pdf").into(),
                ext: "PDF".into(),
                size: "248 KB".into(),
                state: 0,
                progress: 0.0,
            }])),
            ..Default::default()
        },
    ];
    ui.set_messages(ModelRc::new(VecModel::from(msgs)));
    let mem_mb = |label: &str| {
        if let Some(m) = oxigram_core::mem::usage() {
            println!("MEM {label}: {:.1} MB", m.bytes as f64 / (1024.0 * 1024.0));
        }
    };
    window.set_size(slint::PhysicalSize::new(1280, 760));
    ui.show().unwrap();
    ui.global::<crate::Theme>().set_webk(true);
    save(&window, 1280, 760, &path);
    mem_mb("webk-main");
    if std::env::var_os("OXIGRAM_SHOT_ALL").is_some() {
        let out_dir = std::path::PathBuf::from(std::env::var("OXIGRAM_SHOT_DIR").unwrap());
        ui.global::<crate::Theme>().set_webk(false);
        save(&window, 1280, 760, &out_dir.join("screenshot-dark.png"));
        mem_mb("dark-main");
        ui.global::<crate::Theme>().set_webk(true);
        ui.set_info_title("Oxigram News".into());
        ui.set_info_subtitle("1.2K subscribers".into());
        ui.set_info_initial("O".into());
        ui.set_info_color(crate::format::avatar_color(1));
        ui.set_info_can_mute(true);
        ui.set_info_lines(ModelRc::new(VecModel::from(vec![
            ProfileLine { kind: "username".into(), value: "@oxigram_news".into(), label: "Username".into() },
            ProfileLine { kind: "bio".into(), value: "Fast native Telegram client in Rust & Slint (~15 MB RAM).".into(), label: "Bio".into() },
            ProfileLine { kind: "birthday".into(), value: "February 4, 1984".into(), label: "Birthday".into() },
            ProfileLine { kind: "groups".into(), value: "2 common groups".into(), label: "Common groups".into() },
        ])));
        ui.set_info_media_tabs(ModelRc::new(VecModel::from(vec![
            crate::SharedTab { kind: "photo".into(), label: "Photos".into(), count: 24 },
            crate::SharedTab { kind: "file".into(), label: "Files".into(), count: 8 },
            crate::SharedTab { kind: "link".into(), label: "Links".into(), count: 15 },
        ])));
        ui.set_info_media_kind("photo".into());
        ui.set_info_open(true);
        // Settle the 200ms profile slide animation for the static preview capture.
        std::thread::sleep(std::time::Duration::from_millis(260));
        slint::platform::update_timers_and_animations();
        save(&window, 1280, 760, &out_dir.join("screenshot-webk-info.png"));
        mem_mb("webk-info");
        // Also capture the collapsed avatar-only sidebar and 130% zoom checks.
        ui.set_info_open(false);
        ui.set_sidebar_width(76.0);
        std::thread::sleep(std::time::Duration::from_millis(260));
        slint::platform::update_timers_and_animations();
        save(&window, 1280, 760, &out_dir.join("screenshot-webk-mini.png"));
        mem_mb("webk-mini");
        ui.set_sidebar_width(344.0);
        ui.global::<crate::Theme>().set_scale(1.3);
        save(&window, 1280, 760, &out_dir.join("screenshot-webk-130.png"));
        mem_mb("webk-130");
        // Preview the redesigned Web K floating emoji picker card at default scale.
        ui.global::<crate::Theme>().set_scale(0.9);
        crate::picker::preview_emoji(&ui);
        save(&window, 1280, 760, &out_dir.join("screenshot-webk-picker.png"));
        ui.set_picker_open(false);
        // Preview the expandable language picker list inside Settings -> General.
        crate::i18n::set_language("ru");
        ui.set_language_code("ru".into());
        ui.set_language_label("Русский".into());
        ui.set_settings_page("general".into());
        ui.set_settings_open(true);
        ui.set_settings_language_open(true);
        save(&window, 1280, 760, &out_dir.join("screenshot-webk-lang.png"));
        ui.set_settings_language_open(false);
        ui.set_settings_open(false);
        crate::i18n::set_language("en");
        // Preview issue #51 (editing preserves underline, quote, hidden link, code language)
        // and issue #52 (code block header with language + Copy button, click-to-copy inline code).
        let code_text = "Run cargo check or build:\nfn main() {\n    println!(\"hi\");\n}\nPlain block:\necho ok";
        let span_in = |text: &str, kind: &str, needle: &str, target: Option<&str>| {
            let byte_start = text.find(needle).unwrap();
            let offset = text[..byte_start].encode_utf16().count() as i32;
            let length = needle.encode_utf16().count() as i32;
            oxigram_core::store::chats::Entity {
                kind: kind.into(),
                offset,
                length,
                target: target.map(Into::into),
            }
        };
        let code_entities = [
            span_in(code_text, "code", "cargo check", None),
            span_in(code_text, "pre", "fn main() {\n    println!(\"hi\");\n}", Some("rust")),
            span_in(code_text, "pre", "echo ok", None),
        ];
        let code_blocks = crate::links::split_blocks(code_text, &code_entities, 10, true, false, false);
        let edit_src = "hello world\nSee Oxigram docs";
        let edit_entities = [
            span_in(edit_src, "quote", "hello world", None),
            span_in(edit_src, "underline", "hello world", None),
            span_in(edit_src, "textUrl", "Oxigram", Some("https://github.com/Timon2306/oxigram")),
        ];
        let edit_md = crate::links::markdown_for_message(edit_src, &edit_entities, Some(11), true).unwrap();
        let edit_rich = slint::StyledText::from_markdown(&edit_md).unwrap();
        let restored = crate::messages::to_markup(edit_src, &edit_entities);
        ui.set_messages(ModelRc::new(VecModel::from(vec![
            crate::MessageItem {
                id: 10,
                text: code_text.into(),
                blocks: code_blocks,
                forwarded: "Forwarded from Alice".into(),
                multiline: true,
                wide: true,
                tail: true,
                time: "16:28".into(),
                ..Default::default()
            },
            crate::MessageItem {
                id: 11,
                text: edit_src.into(),
                rich: edit_rich,
                linked: true,
                multiline: true,
                outgoing: true,
                tail: true,
                time: "16:29".into(),
                ..Default::default()
            },
        ])));
        save(&window, 1280, 760, &out_dir.join("screenshot-issue52.png"));
        ui.set_bar_mode("edit".into());
        ui.set_bar_title("Editing".into());
        ui.set_bar_text("hello world".into());
        ui.invoke_set_composer(restored.into());
        save(&window, 1280, 760, &out_dir.join("screenshot-issue51.png"));
        ui.set_bar_mode("".into());
        ui.invoke_set_composer("".into());
    }
}
