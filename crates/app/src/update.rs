//! What a person sees of `bolttext_update`: a button in the line at the bottom when a newer BoltText is ready, and a word when
//! something about it went wrong. The version is looked for and fetched on other threads, and nothing is put into place before
//! somebody presses the button.

use std::{path::Path, sync::Arc, time::Duration};

use bolttext_update::{Fault, Found, Package, Standing, Under, Updates};
use gpui_kit::{
    App, AsyncApp, Global, SharedString, Window,
    component::{
        WindowExt as _,
        notification::{Notification, NotificationType},
    },
};

use crate::{
    desk,
    i18n::t,
    light::{self, Light},
    settings::Settings,
    win,
};

/// The first look after a start: whoever has opened a file reads it first.
const FIRST: Duration = Duration::from_secs(30);
/// How often it is asked whether it is time for the next look.
const TICK: Duration = Duration::from_secs(20 * 60);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Rests,
    Looks,
    /// How much of the new version is here.
    Fetches(f32),
    /// There is a new version. `ready`: it is here, and one press puts it into place.
    New {
        ready: bool,
    },
    Installs,
}

struct Updating {
    core: Arc<Updates>,
    /// How the next one is started, for a check: like this one.
    words: Vec<String>,
    phase: Phase,
    found: Option<Found>,
    /// Somebody has asked, and wants to hear the answer whatever it is.
    asked: bool,
    /// There is no such version: only the window is looked at.
    pretends: bool,
}

impl Global for Updating {}

fn set(cx: &mut AsyncApp, phase: Phase) {
    cx.update(|cx| {
        cx.global_mut::<Updating>().phase = phase;
        cx.refresh_windows();
    });
}

/// `data`: the folder of the settings.
pub fn begin(data: &Path, cx: &mut App) {
    let core = Arc::new(Updates::new(data));
    let words = match bolttext_update::FOR_CHECKS {
        Some(_) => vec!["--offscreen".into(), "--data".into(), win::word_of(data)],
        None => Vec::new(),
    };
    cx.set_global(Updating {
        core: core.clone(),
        words,
        phase: Phase::Rests,
        found: None,
        asked: false,
        pretends: false,
    });
    cx.spawn(async move |cx| {
        let begun = cx.background_executor().spawn({
            let core = core.clone();
            async move { core.begin() }
        });
        let begun = begun.await;
        if let Some(fault) = begun.fault {
            say(words_of(&fault), NotificationType::Warning, cx);
        }
        if let Some(found) = begun.ready {
            cx.update(|cx| cx.global_mut::<Updating>().found = Some(found));
            set(cx, Phase::New { ready: true });
        }
        cx.background_executor().timer(FIRST).await;
        cx.background_executor()
            .spawn({
                let core = core.clone();
                async move { core.tidy() }
            })
            .await;
        loop {
            let wants = cx.update(|cx| cx.global::<Settings>().updates && is_free(cx));
            if wants && core.is_due() {
                look(cx).await;
            }
            cx.background_executor().timer(TICK).await;
        }
    })
    .detach();
}

/// For a check that nobody sees: as if this version were ready. A press only lets the button glow.
pub fn pretend(version: &str, cx: &mut App) {
    let core = Arc::new(Updates::new(&std::env::temp_dir().join("bolttext-no-updates")));
    let found = Some(Found::pretended(version));
    cx.set_global(Updating {
        core,
        words: Vec::new(),
        phase: Phase::New { ready: true },
        found,
        asked: false,
        pretends: true,
    });
    cx.refresh_windows();
}

fn is_free(cx: &App) -> bool {
    matches!(cx.global::<Updating>().phase, Phase::Rests | Phase::New { .. })
}

/// Looks for a newer version, and fetches it where this copy can put it into place.
async fn look(cx: &mut AsyncApp) {
    let core = cx.update(|cx| cx.global::<Updating>().core.clone());
    let was = cx.update(|cx| cx.global::<Updating>().phase);
    if was == Phase::Rests {
        // Otherwise the button stays while it looks.
        set(cx, Phase::Looks);
    }
    let looked = cx.background_executor().spawn({
        let core = core.clone();
        async move { core.look() }
    });
    let found = match looked.await {
        Ok(Some(found)) => found,
        Ok(None) => {
            cx.update(|cx| cx.global_mut::<Updating>().found = None);
            set(cx, Phase::Rests);
            let said = format!(
                "{} {}",
                t("You have the latest version,", "У вас последняя версия,"),
                bolttext_update::VERSION
            );
            return answer(said.into(), NotificationType::Success, cx);
        }
        Err(fault) => {
            set(cx, was);
            return answer(words_of(&fault), NotificationType::Warning, cx);
        }
    };
    cx.update(|cx| cx.global_mut::<Updating>().found = Some(found.clone()));
    if core.standing() != Standing::Updates {
        set(cx, Phase::New { ready: false });
        return answer(how_to_get(core.standing()).into(), NotificationType::Info, cx);
    }
    let (tell, hear) = async_channel::unbounded();
    let fetched = cx.background_executor().spawn(async move {
        let mut told = 0.0;
        core.fetch(&found, &mut |part| {
            if part - told >= 0.02 {
                told = part;
                let _ = tell.try_send(part);
            }
            true
        })
    });
    while let Ok(part) = hear.recv().await {
        set(cx, Phase::Fetches(part));
    }
    match fetched.await {
        // The button says it.
        Ok(()) => {
            cx.update(|cx| cx.global_mut::<Updating>().asked = false);
            set(cx, Phase::New { ready: true });
        }
        Err(fault) => {
            cx.update(|cx| cx.global_mut::<Updating>().found = None);
            set(cx, Phase::Rests);
            answer(words_of(&fault), NotificationType::Warning, cx);
        }
    }
}

/// Says it if somebody has asked.
fn answer(said: SharedString, kind: NotificationType, cx: &mut AsyncApp) {
    if cx.update(|cx| std::mem::take(&mut cx.global_mut::<Updating>().asked)) {
        say(said, kind, cx);
    }
}

/// In the window that was used last. If there is none nobody hears it.
fn say(said: SharedString, kind: NotificationType, cx: &mut AsyncApp) {
    let Some(window) = cx.update(|cx| desk::in_front(cx)) else { return };
    let _ = window.update(cx, |_, window, cx| {
        window.push_notification(Notification::new().message(said).with_type(kind), cx);
    });
}

/// The command: somebody wants to know now.
pub fn ask(cx: &mut App) {
    if !cx.has_global::<Updating>() {
        return;
    }
    let updating = cx.global_mut::<Updating>();
    updating.asked = true;
    if matches!(updating.phase, Phase::Rests | Phase::New { ready: false }) {
        cx.spawn(async move |cx| look(cx).await).detach();
    } else if updating.phase == (Phase::New { ready: true }) {
        updating.asked = false;
        cx.spawn(async move |cx| {
            let said = t(
                "The new version is here. Press “Update” at the bottom.",
                "Новая версия уже здесь. Нажмите «Обновить» внизу.",
            );
            say(said.into(), NotificationType::Info, cx);
        })
        .detach();
    }
}

/// The button in the line at the bottom, if there is something to press.
pub struct Offer {
    pub label: &'static str,
    pub hint: SharedString,
    /// One press puts it into place. Otherwise it leads to the page of the release.
    pub ready: bool,
    /// It has been pressed.
    pub under_way: bool,
}

pub fn offer(cx: &App) -> Option<Offer> {
    let updating = cx.try_global::<Updating>()?;
    let version = &updating.found.as_ref()?.version;
    let (ready, under_way) = match updating.phase {
        Phase::New { ready } => (ready, false),
        Phase::Installs => (true, true),
        // It is looked for once more while an older one waits: the button stays.
        _ => return None,
    };
    let hint = match ready {
        true => format!(
            "BoltText {version}. {}",
            t("Your texts stay open, saved or not.", "Тексты останутся открытыми, даже несохранённые.")
        ),
        false => format!("BoltText {version}. {}", how_to_get(updating.core.standing())),
    };
    let label = if ready { light::word() } else { t("New version", "Новая версия") };
    Some(Offer { label, hint: hint.into(), ready, under_way })
}

/// What a copy that is not updated by itself needs.
fn how_to_get(standing: Standing) -> &'static str {
    match standing {
        Standing::Passing => t(
            "Move BoltText into Applications, and it will update itself.",
            "Перенесите BoltText в «Программы», и он будет обновляться сам.",
        ),
        Standing::Package(Package::Deb | Package::Rpm) => {
            t("There is a new package on GitHub.", "Новый пакет лежит на GitHub.")
        }
        Standing::NotOurs => t(
            "Whoever installed BoltText on this computer can update it.",
            "Обновить может тот, кто установил BoltText на этом компьютере.",
        ),
        Standing::Updates | Standing::Package(_) | Standing::Loose => {
            t("You can get it on GitHub.", "Её можно скачать на GitHub.")
        }
    }
}

fn words_of(fault: &Fault) -> SharedString {
    let said = match fault {
        Fault::Offline(why) => {
            format!(
                "{} ({why})",
                t(
                    "GitHub does not answer. BoltText will ask again later.",
                    "GitHub не отвечает. BoltText спросит позже."
                )
            )
        }
        Fault::Untrusted(why) => format!(
            "{} ({why})",
            t(
                "The new version was not taken: it is not what was signed.",
                "Новая версия не принята: подпись не сошлась."
            )
        ),
        Fault::NoSpace => t(
            "There is not enough room on the disk for the new version.",
            "На диске не хватает места для новой версии.",
        )
        .into(),
        Fault::Disk(why) => {
            format!("{} ({why})", t("The new version could not be written.", "Новую версию не удалось записать."))
        }
        Fault::NotAllowed => {
            t("The system does not let BoltText change itself.", "Система не даёт BoltText обновить себя.").into()
        }
        Fault::Install(code) => {
            let code = code.map_or_else(String::new, |code| format!(" ({code})"));
            format!(
                "{}{code}",
                t("The update did not work. Everything is as it was.", "Обновить не удалось, всё осталось как было.")
            )
        }
        Fault::Stopped => t("The download was stopped.", "Загрузка остановлена.").into(),
    };
    said.into()
}

/// The button is pressed.
pub fn press(window: &mut Window, cx: &mut App) {
    let updating = cx.global::<Updating>();
    let (core, words) = (updating.core.clone(), updating.words.clone());
    let Some(found) = updating.found.clone() else { return };
    match updating.phase {
        Phase::New { ready: true } => {}
        Phase::New { ready: false } => return cx.open_url(&found.page()),
        _ => return,
    }
    cx.global_mut::<Updating>().phase = Phase::Installs;
    // At once under the hand: the files take a moment.
    let workspace = desk::workspace_of(window.window_handle(), cx);
    if let Some(workspace) = &workspace {
        workspace.update(cx, |workspace, cx| workspace.glow(window, cx)).detach();
    }
    cx.refresh_windows();
    if cx.global::<Updating>().pretends {
        return;
    }
    cx.spawn(async move |cx| {
        let install = cx.background_executor().spawn({
            let core = core.clone();
            async move { core.install(&found, &words) }
        });
        let fault = match install.await {
            Ok(Under::Installer(mut installer)) => {
                // It asks this program to make way, and then nobody is left to hear this.
                loop {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    match installer.try_wait() {
                        Ok(None) => {}
                        Ok(Some(end)) => break Fault::Install(end.code()),
                        Err(_) => break Fault::Install(None),
                    }
                }
            }
            Ok(Under::Waits) => {
                cx.background_executor().timer(Light::needs()).await;
                cx.update(desk::quit);
                // Still here: something could not be written down, and the person is asked about it. The helper gives up by itself.
                cx.background_executor().timer(Duration::from_secs(2)).await;
                Fault::Stopped
            }
            Err(fault) => fault,
        };
        if cx.update(|cx| desk::leave::is_standing(cx)) {
            return;
        }
        cx.background_executor().spawn(async move { core.gave_up() }).await;
        if let Some(workspace) = workspace {
            workspace.update(cx, |workspace, cx| workspace.ebb(cx));
        }
        set(cx, Phase::New { ready: !matches!(fault, Fault::Untrusted(_)) });
        if fault != Fault::Stopped {
            say(words_of(&fault), NotificationType::Warning, cx);
        }
    })
    .detach();
}
