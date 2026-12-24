//! The speller of macOS. It lives in a program of its own, and `NSSpellChecker` asks it.

use std::ops::Range;

use objc2::rc::autoreleasepool;
use objc2_app_kit::NSSpellChecker;
use objc2_foundation::{NSRange, NSString};

/// macOS writes "en_GB" where the rest of the program says "en-GB".
pub struct Checker {
    language: String,
    /// What is skipped is skipped in the texts of this number.
    tag: isize,
}

pub fn languages() -> Vec<String> {
    autoreleasepool(|_| {
        let all = NSSpellChecker::sharedSpellChecker().availableLanguages();
        all.iter().map(|language| language.to_string().replace('_', "-")).collect()
    })
}

/// Those that are ticked in the settings of the keyboard.
pub fn preferred() -> Vec<String> {
    autoreleasepool(|_| {
        let all = NSSpellChecker::sharedSpellChecker().userPreferredLanguages();
        all.iter().map(|language| language.to_string().replace('_', "-")).collect()
    })
}

impl Checker {
    pub fn new(language: &str) -> Option<Self> {
        languages()
            .iter()
            .any(|l| l == language)
            .then(|| Self { language: language.replace('-', "_"), tag: NSSpellChecker::uniqueSpellDocumentTag() })
    }

    /// The wrong words of a text, as places in UTF-16.
    pub fn mistakes(&self, text: &str) -> Vec<Range<usize>> {
        autoreleasepool(|_| {
            let speller = NSSpellChecker::sharedSpellChecker();
            let (text, language) = (NSString::from_str(text), NSString::from_str(&self.language));
            let mut out: Vec<Range<usize>> = Vec::new();
            loop {
                let from = out.last().map_or(0, |last| last.end);
                if from >= text.length() {
                    return out;
                }
                // SAFETY: the number of words is not asked for.
                let found = unsafe {
                    speller.checkSpellingOfString_startingAt_language_wrap_inSpellDocumentWithTag_wordCount(
                        &text,
                        from as isize,
                        Some(&language),
                        false,
                        self.tag,
                        std::ptr::null_mut(),
                    )
                };
                // Nothing more: a place that is nowhere, of no length.
                if found.length == 0 || found.location < from {
                    return out;
                }
                out.push(found.location..found.location + found.length);
            }
        })
    }

    pub fn suggest(&self, word: &str) -> Vec<String> {
        autoreleasepool(|_| {
            let (word, language) = (NSString::from_str(word), NSString::from_str(&self.language));
            let whole = NSRange { location: 0, length: word.length() };
            let found = NSSpellChecker::sharedSpellChecker().guessesForWordRange_inString_language_inSpellDocumentWithTag(
                whole,
                &word,
                Some(&language),
                self.tag,
            );
            found.map(|all| all.iter().map(|word| word.to_string()).collect()).unwrap_or_default()
        })
    }

    pub fn learn(&mut self, word: &str) {
        autoreleasepool(|_| NSSpellChecker::sharedSpellChecker().learnWord(&NSString::from_str(word)));
    }

    pub fn skip(&mut self, word: &str) {
        autoreleasepool(|_| {
            NSSpellChecker::sharedSpellChecker().ignoreWord_inSpellDocumentWithTag(&NSString::from_str(word), self.tag);
        });
    }
}
