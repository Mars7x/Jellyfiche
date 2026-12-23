"""Regenerate compiled accent lookup from the checked-in user CSV."""
from pathlib import Path
import csv
rows=list(csv.DictReader(Path('data/file_type_colours.csv').open()))
palette={}; conditional=[]
for r in rows:
 name=r['file_type']; col=r['hex_code']
 if '(identified' in name or '(confirmed' in name or '(application bundle)' in name:
  conditional.append(name);continue
 name=name.split(' (')[0]
 for ext in name.upper().split(' / '):
  assert ext not in palette,ext
  palette[ext]=int(col[1:],16)
for dest,src in {'TIF':'TIFF','MID':'MIDI','HTM':'HTML','YML':'YAML','CXX':'CPP','CC':'CPP','HPP':'H','WOFF':'WOFF2','FLATPAKREF':'FLATPAK','FLATPAKREPO':'FLATPAK','M4V':'MP4','OPUS':'OGG','SQLITE3':'SQLITE','SO':'SO'}.items():palette[dest]=palette[src]
text='//! User-supplied accent values. See data/file_type_colours.csv.\n// Conditional brand overrides require content identification and are not guessed.\npub const ACCENTS: &[(&str, u32)] = &[\n'+''.join(f'    ("{k}", 0x{v:06x}),\n' for k,v in sorted(palette.items()))+'];\n'
text+='''pub fn accent(ext: &str) -> Option<u32> {
    ACCENTS.binary_search_by_key(&ext, |(key, _)| *key).ok().map(|i| ACCENTS[i].1)
}
#[cfg(test)]
mod tests {
    #[test]
    fn sorted_unique_values_and_ambiguous_fallbacks() {
        assert!(super::ACCENTS.windows(2).all(|p| p[0].0 < p[1].0));
        assert_eq!(super::accent("MP4"), Some(0x8b5cf6));
        assert_eq!(super::accent("FLATPAK"), Some(0x4a90d9));
        assert_eq!(super::accent("TAR.GZ"), Some(0xd6a647));
        assert_eq!(super::accent("MD"), Some(0x7d8796));
        assert_eq!(super::accent("CDI"), Some(0x9ca8b8));
        for key in ["KEY", "WAD", "VPK", "PTX", "PT", "PTH", "FIG"] {
            assert_eq!(super::accent(key), None);
        }
    }
}
'''
Path('crates/jellyfiche-core/src/type_accents.rs').write_text(text)
