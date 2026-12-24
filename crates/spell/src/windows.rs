//! The speller of Windows, with the dictionaries of the languages that are installed there.

use std::ops::Range;

use windows::{
    System::UserProfile::GlobalizationPreferences,
    Win32::{
        Globalization::{ISpellChecker, ISpellCheckerFactory, SpellCheckerFactory},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IEnumString,
        },
    },
    core::{HSTRING, PWSTR},
};

pub struct Checker(ISpellChecker);

fn factory() -> windows::core::Result<ISpellCheckerFactory> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        CoCreateInstance(&SpellCheckerFactory, None, CLSCTX_INPROC_SERVER)
    }
}

fn strings(list: windows::core::Result<IEnumString>) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(list) = list else { return out };
    loop {
        let mut one = [PWSTR::null()];
        let mut count = 0;
        unsafe {
            if list.Next(&mut one, Some(&mut count)).is_err() || count == 0 || one[0].is_null() {
                return out;
            }
            out.extend(one[0].to_string());
            CoTaskMemFree(Some(one[0].0.cast()));
        }
    }
}

pub fn languages() -> Vec<String> {
    factory().map(|f| strings(unsafe { f.SupportedLanguages() })).unwrap_or_default()
}

pub fn preferred() -> Vec<String> {
    GlobalizationPreferences::Languages()
        .map(|all| all.into_iter().map(|tag| tag.to_string()).collect())
        .unwrap_or_default()
}

impl Checker {
    pub fn new(language: &str) -> Option<Self> {
        unsafe { factory().ok()?.CreateSpellChecker(&HSTRING::from(language)) }.ok().map(Self)
    }

    /// The wrong words of a text, as places in UTF-16.
    pub fn mistakes(&self, text: &str) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        unsafe {
            let Ok(found) = self.0.Check(&HSTRING::from(text)) else { return out };
            loop {
                let mut one = None;
                if found.Next(&mut one).is_err() {
                    return out;
                }
                let Some(one) = one else { return out };
                if let (Ok(start), Ok(length)) = (one.StartIndex(), one.Length()) {
                    out.push(start as usize..(start + length) as usize);
                }
            }
        }
    }

    pub fn suggest(&self, word: &str) -> Vec<String> {
        strings(unsafe { self.0.Suggest(&HSTRING::from(word)) })
    }

    pub fn learn(&mut self, word: &str) {
        let _ = unsafe { self.0.Add(&HSTRING::from(word)) };
    }

    pub fn skip(&mut self, word: &str) {
        let _ = unsafe { self.0.Ignore(&HSTRING::from(word)) };
    }
}
