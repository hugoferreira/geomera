use super::Editor;
use eframe::egui::{self, Event, Key, Modifiers, ViewportCommand};
use objc2::rc::Retained;
use objc2::runtime::Sel;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAlert, NSAlertFirstButtonReturn, NSAlertSecondButtonReturn, NSApplication,
    NSEventModifierFlags, NSMenu, NSMenuItem, NSModalResponseOK, NSOpenPanel, NSSavePanel,
};
use objc2_foundation::{NSObject, NSString};
use std::cell::RefCell;
use std::ffi::{CStr, OsStr};
use std::os::unix::ffi::OsStrExt;
use std::path::PathBuf;

mod about;

#[derive(Clone, Copy)]
enum Command {
    About,
    New,
    Open,
    Save,
    SaveAs,
    Close,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    SelectAll,
    Source,
    Preview,
    Diagnostics,
    Fit,
    ZoomIn,
    ZoomOut,
}

impl Command {
    fn text_action(self) -> Option<Sel> {
        Some(match self {
            Self::Undo => sel!(undo:),
            Self::Redo => sel!(redo:),
            Self::Cut => sel!(cut:),
            Self::Copy => sel!(copy:),
            Self::Paste => sel!(paste:),
            Self::SelectAll => sel!(selectAll:),
            _ => return None,
        })
    }
}

#[derive(Default)]
struct MenuActions {
    commands: RefCell<Vec<Command>>,
    pending: RefCell<Vec<Command>>,
    context: egui::Context,
}

define_class!(
    // SAFETY: AppKit calls the action on the main thread with its NSMenuItem sender.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = MenuActions]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(geomeraMenuAction:))]
        fn activate(&self, sender: &NSMenuItem) {
            let actions = self.ivars();
            actions.pending.borrow_mut().push(actions.commands.borrow()[sender.tag() as usize]);
            actions.context.request_repaint();
        }
    }
);

pub(super) struct Menu {
    target: Retained<MenuTarget>,
    items: Vec<(Command, Retained<NSMenuItem>)>,
    edit: Retained<NSMenu>,
}

impl Menu {
    fn install(ctx: &egui::Context) -> Self {
        let mtm = main_thread();
        let target = mtm.alloc::<MenuTarget>().set_ivars(MenuActions {
            context: ctx.clone(),
            ..Default::default()
        });
        // SAFETY: The allocated object is initialized exactly once.
        let target: Retained<MenuTarget> = unsafe { msg_send![super(target), init] };
        let cmd = NSEventModifierFlags::Command;
        let shift_cmd = cmd | NSEventModifierFlags::Shift;
        let root = NSMenu::new(mtm);

        let application = submenu(&root, "Geomera");
        let file = submenu(&root, "File");
        let edit = submenu(&root, "Edit");
        let mut menu = Self {
            target,
            items: Vec::new(),
            edit: edit.clone(),
        };
        menu.add(&application, "About Geomera", Command::About, "", cmd);
        application.addItem(&NSMenuItem::separatorItem(mtm));
        let services = submenu(&application, "Services");
        application.addItem(&NSMenuItem::separatorItem(mtm));
        system_item(&application, "Hide Geomera", sel!(hide:), "h", cmd);
        system_item(
            &application,
            "Hide Others",
            sel!(hideOtherApplications:),
            "h",
            cmd | NSEventModifierFlags::Option,
        );
        system_item(
            &application,
            "Show All",
            sel!(unhideAllApplications:),
            "",
            cmd,
        );
        application.addItem(&NSMenuItem::separatorItem(mtm));
        menu.add(&application, "Quit Geomera", Command::Close, "q", cmd);

        menu.add(&file, "New Sketch", Command::New, "n", cmd);
        menu.add(&file, "Open…", Command::Open, "o", cmd);
        file.addItem(&NSMenuItem::separatorItem(mtm));
        menu.add(&file, "Save", Command::Save, "s", cmd);
        menu.add(&file, "Save As…", Command::SaveAs, "s", shift_cmd);
        file.addItem(&NSMenuItem::separatorItem(mtm));
        menu.add(&file, "Close Window", Command::Close, "w", cmd);

        edit.setAutoenablesItems(false);
        menu.add(&edit, "Undo", Command::Undo, "z", cmd);
        menu.add(&edit, "Redo", Command::Redo, "z", shift_cmd);
        edit.addItem(&NSMenuItem::separatorItem(mtm));
        menu.add(&edit, "Cut", Command::Cut, "x", cmd);
        menu.add(&edit, "Copy", Command::Copy, "c", cmd);
        menu.add(&edit, "Paste", Command::Paste, "v", cmd);
        menu.add(&edit, "Select All", Command::SelectAll, "a", cmd);

        let view = submenu(&root, "View");
        menu.add(&view, "Show Source", Command::Source, "1", cmd);
        menu.add(&view, "Show Preview", Command::Preview, "2", cmd);
        menu.add(&view, "Toggle Diagnostics", Command::Diagnostics, "", cmd);
        view.addItem(&NSMenuItem::separatorItem(mtm));
        menu.add(&view, "Fit Sketch to View", Command::Fit, "0", cmd);
        menu.add(&view, "Zoom In", Command::ZoomIn, "=", cmd);
        menu.add(&view, "Zoom Out", Command::ZoomOut, "-", cmd);
        view.addItem(&NSMenuItem::separatorItem(mtm));
        system_item(
            &view,
            "Enter Full Screen",
            sel!(toggleFullScreen:),
            "f",
            cmd | NSEventModifierFlags::Control,
        );

        let window = submenu(&root, "Window");
        system_item(&window, "Minimize", sel!(performMiniaturize:), "m", cmd);
        system_item(&window, "Zoom", sel!(performZoom:), "", cmd);
        window.addItem(&NSMenuItem::separatorItem(mtm));
        system_item(
            &window,
            "Bring All to Front",
            sel!(arrangeInFront:),
            "",
            cmd,
        );

        let app = NSApplication::sharedApplication(mtm);
        about::install_app_icon(&app);
        app.setServicesMenu(Some(&services));
        app.setWindowsMenu(Some(&window));
        app.setMainMenu(Some(&root));
        menu
    }

    fn add(
        &mut self,
        menu: &NSMenu,
        title: &str,
        command: Command,
        key: &str,
        modifiers: NSEventModifierFlags,
    ) {
        let item = system_item(menu, title, sel!(geomeraMenuAction:), key, modifiers);
        item.setTag(self.items.len() as isize);
        self.target.ivars().commands.borrow_mut().push(command);
        // SAFETY: The target implements the selector and Menu retains it until
        // Drop clears the items' target references.
        unsafe { item.setTarget(Some(&self.target)) };
        self.items.push((command, item));
    }

    fn take_pending(&self) -> Vec<Command> {
        std::mem::take(&mut *self.target.ivars().pending.borrow_mut())
    }

    fn use_dialog_edit_actions(&self, in_dialog: bool) {
        // The native text fields in file panels use the responder chain.
        // Route their shortcuts back to the source editor once the panel closes.
        for (command, item) in &self.items {
            let Some(action) = command.text_action() else {
                continue;
            };
            // SAFETY: Both selectors take a sender, and the explicit target is
            // retained by the menu for the lifetime of this binding.
            unsafe {
                if in_dialog {
                    item.setTarget(None);
                    item.setAction(Some(action));
                } else {
                    item.setTarget(Some(&self.target));
                    item.setAction(Some(sel!(geomeraMenuAction:)));
                }
            }
        }
        self.edit.setAutoenablesItems(in_dialog);
        if in_dialog {
            self.edit.update();
        }
    }

    pub(super) fn refresh(&self, editor: &Editor) {
        for (command, item) in &self.items {
            let enabled = match command {
                Command::Undo => editor.source.can_undo(),
                Command::Redo => editor.source.can_redo(),
                _ => continue,
            };
            item.setEnabled(enabled);
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        for (_, item) in &self.items {
            // SAFETY: Clear both the action and the target before releasing the target.
            unsafe {
                item.setAction(None);
                item.setTarget(None);
            }
        }
    }
}

fn main_thread() -> MainThreadMarker {
    MainThreadMarker::new().expect("AppKit menus must run on the main thread")
}

fn submenu(parent: &NSMenu, title: &str) -> Retained<NSMenu> {
    let mtm = main_thread();
    let item = NSMenuItem::new(mtm);
    item.setTitle(&NSString::from_str(title));
    let menu = NSMenu::new(mtm);
    menu.setTitle(&NSString::from_str(title));
    item.setSubmenu(Some(&menu));
    parent.addItem(&item);
    menu
}

fn system_item(
    menu: &NSMenu,
    title: &str,
    action: Sel,
    key: &str,
    modifiers: NSEventModifierFlags,
) -> Retained<NSMenuItem> {
    // SAFETY: All selectors used here are AppKit actions taking a single sender.
    let item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            main_thread().alloc(),
            &NSString::from_str(title),
            Some(action),
            &NSString::from_str(key),
        )
    };
    item.setKeyEquivalentModifierMask(modifiers);
    menu.addItem(&item);
    item
}

fn selected_path(panel: &NSSavePanel) -> Option<PathBuf> {
    if panel.runModal() != NSModalResponseOK {
        return None;
    }
    let url = panel.URL()?;
    // SAFETY: A panel returns a file URL whose filesystem representation is a
    // NUL-terminated string. Copy it into the path while the URL is still alive.
    let bytes = unsafe { CStr::from_ptr(url.fileSystemRepresentation().as_ptr()) }.to_bytes();
    Some(PathBuf::from(OsStr::from_bytes(bytes)))
}

impl Editor {
    pub(super) fn with_native_menu(mut self, ctx: &egui::Context) -> Self {
        self.native_menu = Some(Menu::install(ctx));
        self
    }

    pub(super) fn handle_native_menu(&mut self, ctx: &egui::Context) {
        let Some(menu) = &self.native_menu else {
            return;
        };
        for command in menu.take_pending() {
            match command {
                Command::About => self.show_about(),
                Command::New if self.confirm_document_change() => {
                    self.replace_document(ctx, "sketch untitled\n".into(), None);
                }
                Command::Open => self.open_document(ctx),
                Command::Save => {
                    self.save();
                }
                Command::SaveAs => {
                    self.save_as();
                }
                Command::Close => {
                    ctx.send_viewport_cmd(ViewportCommand::Close);
                    break;
                }
                Command::Source => self.focus_source(),
                Command::Preview => self.workspace.reveal_preview(),
                Command::Diagnostics => self.workspace.toggle_diagnostics(),
                Command::Fit | Command::ZoomIn | Command::ZoomOut => {
                    self.workspace.reveal_preview();
                    match command {
                        Command::Fit => self.view.fit(),
                        Command::ZoomIn => self.view.zoom_by(1.25),
                        _ => self.view.zoom_by(0.8),
                    }
                }
                Command::Undo => self.source_menu_event(ctx, command_key(Key::Z, false)),
                Command::Redo => self.source_menu_event(ctx, command_key(Key::Z, true)),
                Command::Cut => self.source_menu_event(ctx, Event::Cut),
                Command::Copy => self.source_menu_event(ctx, Event::Copy),
                Command::Paste => {
                    self.cancel_point_drag(ctx);
                    self.focus_source();
                    ctx.send_viewport_cmd(ViewportCommand::RequestPaste);
                }
                Command::SelectAll => self.source_menu_event(ctx, command_key(Key::A, false)),
                Command::New => {}
            }
        }
    }

    fn focus_source(&mut self) {
        self.workspace.reveal_source();
        self.source.request_focus();
    }

    fn source_menu_event(&mut self, ctx: &egui::Context, event: Event) {
        // Deliver menu edits through the same editor input path as keyboard edits.
        self.cancel_point_drag(ctx);
        self.focus_source();
        ctx.input_mut(|input| input.events.push(event));
    }

    fn open_document(&mut self, ctx: &egui::Context) {
        let panel = NSOpenPanel::openPanel(main_thread());
        let Some(path) = self.run_dialog(|| selected_path(&panel)) else {
            return;
        };
        if !self.confirm_document_change() {
            return;
        }
        match std::fs::read_to_string(&path) {
            Ok(text) => self.replace_document(ctx, text, Some(path)),
            Err(error) => self.report_file_error(&path, error),
        }
    }

    fn replace_document(&mut self, ctx: &egui::Context, text: String, path: Option<PathBuf>) {
        self.cancel_point_drag(ctx);
        // Load on the existing buffer so revisions stay distinct from any
        // results the preview worker has queued for the previous sketch.
        self.source.load(&text);
        self.completion.reset_document();
        self.saved_revision = self.source.version();
        self.disk_source = text;
        self.path = path;
        self.untitled_name = "Untitled";
        self.file_error = None;
        self.preview = None;
        self.last_solved = None;
        self.branch = 0;
        self.branch_chosen = false;
        self.view.fit();
        self.workspace = Default::default();
        self.source_hover.clear();
        self.focus_source();
        self.queue_source_preview(ctx);
    }

    pub(super) fn save_as(&mut self) -> bool {
        let panel = NSSavePanel::savePanel(main_thread());
        let name = self.path.as_ref().and_then(|path| path.file_name());
        let name = name.map_or_else(|| "Untitled.geom".into(), OsStr::to_string_lossy);
        panel.setNameFieldStringValue(&NSString::from_str(&name));
        let Some(path) = self.run_dialog(|| selected_path(&panel)) else {
            return false;
        };
        let check_disk = self.path.as_ref().is_some_and(|current| {
            current == &path
                || std::fs::canonicalize(current).is_ok_and(|current| {
                    std::fs::canonicalize(&path).is_ok_and(|target| current == target)
                })
        });
        self.write_source(path, check_disk)
    }

    pub(super) fn confirm_document_change(&mut self) -> bool {
        if self.saved_revision == self.source.version() {
            return true;
        }

        let alert = NSAlert::new(main_thread());
        alert.setMessageText(&NSString::from_str("Save changes to the current sketch?"));
        alert.setInformativeText(&NSString::from_str(
            "Your changes will be lost if you don’t save them.",
        ));
        alert.addButtonWithTitle(&NSString::from_str("Save"));
        alert.addButtonWithTitle(&NSString::from_str("Don’t Save"));
        alert.addButtonWithTitle(&NSString::from_str("Cancel"));
        match self.run_dialog(|| alert.runModal()) {
            response if response == NSAlertFirstButtonReturn => self.save(),
            response if response == NSAlertSecondButtonReturn => true,
            _ => false,
        }
    }

    fn run_dialog<T>(&self, run: impl FnOnce() -> T) -> T {
        let Some(menu) = &self.native_menu else {
            return run();
        };
        menu.use_dialog_edit_actions(true);
        let result = run();
        menu.use_dialog_edit_actions(false);
        menu.refresh(self);
        result
    }
}

fn command_key(key: Key, shift: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            command: true,
            mac_cmd: true,
            shift,
            ..Modifiers::NONE
        },
    }
}
