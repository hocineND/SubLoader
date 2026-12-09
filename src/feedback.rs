//! Small typed feedback state; no background service or persistent history.
use eframe::egui;
#[derive(Default,Debug,PartialEq,Eq)]
pub(crate) enum Feedback{
    #[default] Idle,
    Running(String),
    Success(String),
    Partial(String),
    Error(String),
}
impl Feedback{
    pub(crate) fn show(&self,ui:&mut egui::Ui){
        let (prefix,message,color)=match self{
            Self::Idle=>return,
            Self::Running(message)=>("In progress",message,ui.visuals().text_color()),
            Self::Success(message)=>("Completed",message,ui.visuals().text_color()),
            Self::Partial(message)=>("Limited results",message,ui.visuals().warn_fg_color),
            Self::Error(message)=>("Error",message,ui.visuals().error_fg_color),
        };
        ui.horizontal_wrapped(|ui|{
            if matches!(self,Self::Running(_)){ui.spinner();}
            ui.label(egui::RichText::new(prefix).strong().color(color));
            ui.label(message);
        });
    }
}
