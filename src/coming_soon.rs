use eframe::egui;
use crate::theme::surface;
fn item(ui:&mut egui::Ui,name:&str,description:&str){
    surface(ui,|ui|{ui.horizontal_wrapped(|ui|{ui.strong(name);ui.label(egui::RichText::new("Coming soon").weak());});ui.label(description);});
    ui.add_space(6.0);
}
pub(crate) fn tools(ui:&mut egui::Ui){
    egui::ScrollArea::vertical().show(ui,|ui|{
        for (name,description) in [("Dual-language merge","Combine two subtitle tracks."),("Timing correction","Shift subtitle timestamps."),("Encoding conversion","Repair legacy text encodings."),("Preview and editor","Inspect and edit subtitle cues."),("Format conversion","Convert subtitle formats."),("Cleaning and validation","Inspect and repair subtitle entries."),("Automatic synchronization","Align subtitles with reference audio or text.")]{item(ui,name,description);}
    });
}
pub(crate) fn translation(ui:&mut egui::Ui){
    ui.heading("Translation");
    item(ui,"English → Arabic","Optional offline neural translation.");
    item(ui,"German → Arabic","Offline translation using downloadable models.");
}
pub(crate) fn extensions(ui:&mut egui::Ui){
    ui.heading("Extensions");
    item(ui,"Extension manager","Install and remove optional local processing components.");
    item(ui,"Offline translation engine","Run translation in a separate process on demand.");
}
