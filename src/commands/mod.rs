//! Runs one subcommand. Herdr starts `add`, `focus` and `clear` as plugin actions,
//! `view` as the plugin pane, and `restore` as the startup hook.

pub mod add;
pub mod clear;
pub mod focus;
pub mod restore;

use crate::env::PluginEnv;
use crate::herdr::HerdrCli;
use crate::text_source;
use std::error::Error;

pub const USAGE: &str = "usage: herdr-pins <add|focus|clear|view|restore>";

pub fn run(subcommand: &str) -> Result<(), Box<dyn Error>> {
    match subcommand {
        "add" => {
            let env = PluginEnv::from_process()?;
            let added = add::add(
                &env,
                &HerdrCli::new(&env),
                text_source::read_clipboard,
                add::now_utc()?,
            )?;
            match added.pin {
                add::PinnedAs::NewPin(pin_id) => println!("pinned {pin_id}"),
                add::PinnedAs::ExistingPin(pin_id) => {
                    println!("pin {pin_id} already holds this text")
                }
            }
            Ok(())
        }
        "focus" => {
            let env = PluginEnv::from_process()?;
            match focus::focus(&env, &HerdrCli::new(&env))? {
                focus::Focused::PinPane => println!("focused the pin pane"),
                focus::Focused::NoPinPane => println!("this tab has no pin pane"),
            }
            Ok(())
        }
        "clear" => {
            let env = PluginEnv::from_process()?;
            match clear::clear(&env, &HerdrCli::new(&env))? {
                clear::Cleared::AskedInPinPane => println!("the pin pane asks to confirm"),
                clear::Cleared::NoPins => println!("this tab has no pins"),
            }
            Ok(())
        }
        "view" => {
            let env = PluginEnv::from_process()?;
            crate::viewer::run(&env, &HerdrCli::new(&env))
        }
        "restore" => {
            let env = PluginEnv::from_process()?;
            let reopened = restore::restore(&env, &HerdrCli::new(&env))?;
            println!("reopened the pin pane in {reopened} tabs");
            Ok(())
        }
        _ => Err(format!("unknown subcommand {subcommand:?}\n{USAGE}").into()),
    }
}
