//! Drum-kit notation on the percussion clef.
//!
//! Drums are not written at their General MIDI key: each sound has a place on
//! the five-line staff and a notehead, the common drum-set layout (kick in the
//! bottom space, snare on the third space, toms on the staff, hi-hat and
//! cymbals above it with x heads, pedal hi-hat below). ABC links a written note
//! to its sound with `%%percmap <note> <GM key> [head]`.

/// GM drum key, the written ABC note on the percussion clef, its notehead.
/// Every written note is distinct, so the map reads back without loss.
/// Positions stay within C … e' (the range abcjs's percmap understands).
pub const KIT: &[(u8, &str, Option<&str>)] = &[
    // Kit pieces, at their usual places.
    (35, "E", None),              // Acoustic Bass Drum
    (36, "F", None),              // Bass Drum 1
    (37, "^c", Some("x")),        // Side Stick
    (38, "c", None),              // Acoustic Snare
    (39, "^d", Some("x")),        // Hand Clap
    (40, "_c", None),             // Electric Snare
    (41, "G", None),              // Low Floor Tom
    (42, "g", Some("x")),         // Closed Hi-Hat
    (43, "A", None),              // High Floor Tom
    (44, "D", Some("x")),         // Pedal Hi-Hat
    (45, "B", None),              // Low Tom
    (46, "^g", Some("x")),        // Open Hi-Hat
    (47, "_d", None),             // Low-Mid Tom
    (48, "d", None),              // Hi-Mid Tom
    (49, "a", Some("x")),         // Crash Cymbal 1
    (50, "e", None),              // High Tom
    (51, "f", Some("x")),         // Ride Cymbal 1
    (52, "b", Some("x")),         // Chinese Cymbal
    (53, "^f", Some("harmonic")), // Ride Bell
    (54, "_e", Some("x")),        // Tambourine
    (55, "^b", Some("x")),        // Splash Cymbal
    (56, "^e", Some("triangle")), // Cowbell
    (57, "^a", Some("x")),        // Crash Cymbal 2
    (58, "_g", Some("x")),        // Vibraslap
    (59, "_f", Some("x")),        // Ride Cymbal 2
    // Hand percussion: the free places left.
    (60, "C", None),               // Hi Bongo
    (61, "^C", None),              // Low Bongo
    (62, "_C", None),              // Mute Hi Conga
    (63, "^D", None),              // Open Hi Conga
    (64, "_D", None),              // Low Conga
    (65, "^E", None),              // High Timbale
    (66, "_E", None),              // Low Timbale
    (67, "^F", Some("triangle")),  // High Agogo
    (68, "_F", Some("triangle")),  // Low Agogo
    (69, "^G", Some("x")),         // Cabasa
    (70, "_G", Some("x")),         // Maracas
    (71, "^A", Some("x")),         // Short Whistle
    (72, "_A", Some("x")),         // Long Whistle
    (73, "^B", Some("x")),         // Short Guiro
    (74, "_B", Some("x")),         // Long Guiro
    (75, "c'", Some("x")),         // Claves
    (76, "^c'", None),             // Hi Wood Block
    (77, "_c'", None),             // Low Wood Block
    (78, "d'", Some("x")),         // Mute Cuica
    (79, "^d'", Some("x")),        // Open Cuica
    (80, "e'", Some("triangle")),  // Mute Triangle
    (81, "^e'", Some("triangle")), // Open Triangle
];

/// Where a GM drum key is written, and its notehead.
pub fn written(key: u8) -> Option<(&'static str, Option<&'static str>)> {
    KIT.iter()
        .find(|(k, ..)| *k == key)
        .map(|(_, note, head)| (*note, *head))
}

#[cfg(test)]
mod tests {
    use super::KIT;
    use std::collections::HashSet;

    #[test]
    fn every_written_note_is_distinct() {
        let notes: HashSet<_> = KIT.iter().map(|(_, n, _)| *n).collect();
        assert_eq!(notes.len(), KIT.len());
        let keys: HashSet<_> = KIT.iter().map(|(k, ..)| *k).collect();
        assert_eq!(keys, (35..=81).collect());
    }
}
