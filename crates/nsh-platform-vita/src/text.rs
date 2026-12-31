//! Stands in for the text engine that NSH asks for. There is no text yet.

use nsh_core::TextEngine;

pub struct NoText;

impl TextEngine for NoText {
    type Prepared = ();

    fn prepare(&self, _: &nsh_core::AttributedText) {
        unimplemented!("text is not supported yet");
    }

    fn measure(&self, _: &(), _: Option<nsh_core::Points>) -> nsh_core::Size<nsh_core::Points> {
        unimplemented!("text is not supported yet");
    }

    fn layout(&self, _: &(), _: nsh_core::Size<nsh_core::Points>) -> nsh_core::TextLayout {
        unimplemented!("text is not supported yet");
    }
}
