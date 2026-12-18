//! the footer: what the image check found, where the configuration is and when it was
//! migrated, and that closing the window keeps Marshal running.

use marshal_cli::agent::snapshot::{ImageInfo, ImageLine};
use serde::Serialize;

use crate::host::HostWords;
use crate::state::Context;
use crate::text::plain;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Footer {
    /// the GitHub request budget, none while the window shows no GitHub status.
    pub github: Vec<String>,
    /// one line for each image the agent tracks.
    pub image_lines: Vec<String>,
    pub configuration: String,
    pub note: String,
}

pub(crate) fn value<'a>(lines: &'a [ImageLine], name: &str) -> Option<&'a str> {
    lines
        .iter()
        .find(|line| line.name == name)
        .map(|line| line.value.as_str())
}

fn contract_text(value: &str) -> String {
    if !value.is_empty() && value.chars().all(|c| c.is_ascii_digit()) {
        format!("contract {}", plain(value))
    } else {
        plain(value)
    }
}

fn image_line(index: usize, image: &ImageInfo, words: &HostWords) -> String {
    if value(&image.lines, "golden-vm-version").is_some() {
        return golden_vm_line(image);
    }
    let label = if index == 0 {
        crate::text::capitalised(words.image)
    } else {
        format!(
            "{} {}",
            crate::text::capitalised(words.image_short),
            plain(&image.name)
        )
    };
    let known = ["image", "image-contract", "image-built", "runner"];
    let Some(contract) = value(&image.lines, "image-contract") else {
        return format!("{label}: {}", rest(&image.lines, &[]));
    };
    let mut parts = vec![contract_text(contract)];
    if !matches!(contract, "missing" | "not checked") {
        if let Some(built) = value(&image.lines, "image-built") {
            parts.push(format!("built {}", plain(built)));
        }
        if let Some(runner) = value(&image.lines, "runner") {
            parts.push(format!("runner {}", plain(runner)));
        }
    }
    let other = rest(&image.lines, &known);
    if !other.is_empty() {
        parts.push(other);
    }
    format!("{label}: {}", parts.join(" · "))
}

/// a golden VM that M3's entry names by its own lines, such as the golden macOS VM:
/// "Golden macOS VM: <name> · version 3 · runner 2.330.0 · base published 2026-10-01".
fn golden_vm_line(image: &ImageInfo) -> String {
    let known = [
        "name",
        "golden-vm-version",
        "image-built",
        "runner-version",
        "base-published",
    ];
    let mut parts = Vec::new();
    if let Some(name) = value(&image.lines, "name") {
        parts.push(plain(name));
    }
    if let Some(version) = value(&image.lines, "golden-vm-version") {
        parts.push(format!("version {}", plain(version)));
    }
    if let Some(runner) = value(&image.lines, "runner-version") {
        parts.push(format!("runner {}", plain(runner)));
    }
    if let Some(published) = value(&image.lines, "base-published") {
        parts.push(format!("base published {}", plain(published)));
    }
    let other = rest(&image.lines, &known);
    if !other.is_empty() {
        parts.push(other);
    }
    format!(
        "{}: {}",
        crate::text::capitalised(&plain(&image.name)),
        parts.join(" · ")
    )
}

/// the golden macOS VM's entry on a host with no macOS pool, which the footer does not
/// list: its line says only that the VM is not used.
fn is_unused_golden_vm(image: &ImageInfo) -> bool {
    value(&image.lines, "golden-vm-version").is_some_and(|version| version.starts_with("not used"))
}

/// the lines whose names the reader does not know, as "name value".
fn rest(lines: &[ImageLine], known: &[&str]) -> String {
    lines
        .iter()
        .filter(|line| !known.contains(&line.name.as_str()))
        .map(|line| format!("{} {}", plain(&line.name), plain(&line.value)))
        .collect::<Vec<_>>()
        .join(" · ")
}

/// where the configuration is, and when it was migrated from `config.json` by this
/// agent.
fn configuration_line(context: &Context<'_>) -> String {
    let mut line = format!("Configuration: {}", context.configuration_path);
    let migrated = context
        .snapshot
        .and_then(|snapshot| snapshot.configuration.migration.as_ref())
        .filter(|migration| migration.state == "migrated");
    if let Some(migration) = migrated {
        let when = migration.at.map_or_else(String::new, |at| {
            format!(" {}", context.input.clock.when_with_day(at))
        });
        line.push_str(&format!(
            ", migrated from config.json{when}; config.json is no longer read"
        ));
    }
    line
}

pub fn footer(context: &Context<'_>) -> Footer {
    let images: Vec<&ImageInfo> = context
        .snapshot
        .map(|snapshot| snapshot.images.as_slice())
        .unwrap_or_default()
        .iter()
        .filter(|image| !is_unused_golden_vm(image))
        .collect();
    let image_lines = if images.is_empty() {
        vec![format!(
            "{}: not checked",
            crate::text::capitalised(context.input.words.image)
        )]
    } else {
        images
            .iter()
            .enumerate()
            .map(|(index, image)| image_line(index, image, &context.input.words))
            .collect()
    };
    Footer {
        github: crate::github::footer_lines(context),
        image_lines,
        configuration: configuration_line(context),
        note: context.input.words.close_note.to_string(),
    }
}
