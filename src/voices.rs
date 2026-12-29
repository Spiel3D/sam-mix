//! Voix toutes prêtes. Chacune peut être copiée puis modifiée.
use crate::config::Voice;

pub fn builtin() -> Vec<Voice> {
    let v = |id: &str, name: &str, color: u8, f: fn(&mut Voice)| { let mut v = Voice { id: format!("v-{id}"), name: name.into(), color, ..Default::default() }; f(&mut v); v };
    vec![
        v("grave", "Plus grave", 5, |v| { v.semis = -4.0; v.formant = -2.0; }),
        v("aigu", "Plus aiguë", 7, |v| { v.semis = 4.0; v.formant = 2.0; }),
        v("masc", "Masculine", 5, |v| { v.semis = -6.0; v.formant = -3.0; }),
        v("fem", "Féminine", 7, |v| { v.semis = 6.0; v.formant = 3.0; v.presence = 1.5; }),
        v("enfant", "Enfant", 1, |v| { v.semis = 9.0; v.formant = 5.0; }),
        v("helium", "Hélium", 1, |v| { v.semis = 3.0; v.formant = 8.0; }),
        v("ecureuil", "Écureuil", 1, |v| { v.semis = 12.0; v.formant = 9.0; }),
        v("geant", "Géant", 6, |v| { v.semis = -8.0; v.formant = -6.0; v.verb_size = 35.0; v.verb_mix = 10.0; }),
        v("monstre", "Monstre", 0, |v| { v.semis = -10.0; v.formant = -7.0; v.double = -17.0; v.double_mix = 45.0; v.drive = 45.0; v.verb_size = 45.0; v.verb_mix = 14.0; }),
        v("demon", "Démon", 0, |v| { v.semis = -7.0; v.formant = -4.0; v.double = 5.0; v.double_mix = 55.0; v.chorus = 35.0; v.drive = 30.0; v.verb_size = 70.0; v.verb_mix = 22.0; }),
        v("robot", "Robot", 4, |v| { v.mono = 110.0; v.presence = 4.0; v.chorus = 20.0; v.crush = 12.0; }),
        v("androide", "Androïde", 4, |v| { v.mono = 180.0; v.formant = 2.0; v.ring = 45.0; v.ring_mix = 35.0; v.presence = 3.0; v.gain = 3.0; }),
        v("alien", "Extraterrestre", 3, |v| { v.semis = 5.0; v.formant = -3.0; v.ring = 75.0; v.ring_mix = 45.0; v.vib = 0.7; v.vib_rate = 6.0; v.chorus = 40.0; v.gain = 7.0; }),
        v("fantome", "Fantôme", 6, |v| { v.semis = 2.0; v.vib = 0.6; v.vib_rate = 3.2; v.low = 250.0; v.chorus = 70.0; v.verb_size = 95.0; v.verb_mix = 55.0; }),
        v("ivre", "Ivre", 2, |v| { v.semis = -1.0; v.vib = 1.6; v.vib_rate = 0.7; }),
        v("duo", "À deux voix", 2, |v| { v.double = 4.0; v.double_mix = 75.0; v.chorus = 20.0; v.verb_size = 45.0; v.verb_mix = 12.0; }),
        v("telephone", "Téléphone", 5, |v| { v.low = 420.0; v.high = 3300.0; v.presence = 5.0; v.drive = 25.0; v.gain = 6.0; }),
        v("talkie", "Talkie-walkie", 2, |v| { v.low = 550.0; v.high = 2900.0; v.presence = 7.0; v.drive = 85.0; v.crush = 22.0; v.gain = 5.0; }),
        v("megaphone", "Mégaphone", 1, |v| { v.low = 380.0; v.high = 4800.0; v.presence = 8.0; v.drive = 95.0; v.echo_time = 85.0; v.echo_mix = 14.0; v.echo_back = 10.0; v.gain = 3.0; }),
        v("radio", "Vieille radio", 1, |v| { v.low = 280.0; v.high = 4200.0; v.presence = 3.0; v.drive = 40.0; v.crush = 10.0; v.gain = 5.0; }),
        v("eau", "Sous l'eau", 4, |v| { v.high = 650.0; v.vib = 0.35; v.vib_rate = 2.4; v.chorus = 90.0; v.gain = 0.5; }),
        v("grotte", "Grotte", 6, |v| { v.echo_time = 260.0; v.echo_back = 48.0; v.echo_mix = 34.0; v.verb_size = 90.0; v.verb_mix = 38.0; v.gain = -3.0; }),
        v("stade", "Stade", 5, |v| { v.low = 160.0; v.high = 7500.0; v.presence = 3.0; v.echo_time = 420.0; v.echo_back = 35.0; v.echo_mix = 38.0; v.verb_size = 85.0; v.verb_mix = 24.0; }),
        v("retro", "8 bits", 3, |v| { v.crush = 70.0; v.semis = 3.0; }),
    ]
}
pub fn find(own: &[Voice], id: &str) -> Option<Voice> { if id.is_empty() { None } else { own.iter().find(|v| v.id == id).cloned().or_else(|| builtin().into_iter().find(|v| v.id == id)) } }
