"""Compare exact production filename-search implementations, including cold edits.
Run with configured Rust toolchain: python bench/search-cache.py > results.csv
All result indices are checked against full display-text matching outside timing.
"""
from pathlib import Path
import subprocess, tempfile
root=Path(__file__).resolve().parents[1]
baseline='f7b0ed236e26798a8523abbd7a06b2f0fc437612'
code=r'''
mod before; mod after;
use std::{ffi::OsString,time::Instant};
fn main() {
 println!("fixture,trial,build,edit,matches,nanoseconds");
 for fixture in ["ascii", "unicode", "mixed"] {
  let files:Vec<OsString>=(0..50_000).map(|i| {
   let unicode=fixture=="unicode" || (fixture=="mixed" && i%5==0);
   let prefix=if i%3==0 {if unicode {"RÉport"} else {"Report"}} else if i%3==1 {if unicode {"日本語-capture"} else {"capture"}} else if unicode {"İmage-other"} else {"other"};
   format!("{prefix}-{i:06}.JPEG").into()
  }).collect();
  let queries=if fixture=="unicode" {vec!["r","ré","rép","réport","réport-","réport-00","réport-0","réport","r","capture","cap","c","other","o","","missing"]} else {vec!["r","re","rep","report","report-","report-00","report-0","report","r","capture","cap","c","other","o","","missing"]};
  let reference:Vec<Vec<usize>>=queries.iter().map(|q| files.iter().enumerate().filter_map(|(i,n)| before::label(n).to_lowercase().contains(q).then_some(i)).collect()).collect();
  for trial in 0..32 {
   for build in if trial%2==0 {["before","after"]}else{["after","before"]} {
    let mut order:Vec<_>=(0..files.len()).collect();
    let mut previous="";
    let mut cache=after::MatchCache::default();
    for (edit,query) in queries.iter().enumerate() {
     let start=Instant::now();
     if build=="before" {before::update_matches(&mut order,files.len(),|i| &files[i],Some(previous),query)}
     else {after::update_matches(&mut cache,&mut order,files.len(),|i| &files[i],Some(previous),query)}
     let elapsed=start.elapsed().as_nanos();
     std::hint::black_box(&order);
     assert_eq!(order,reference[edit]);
     if trial>=2 {println!("{fixture},{},{build},{edit},{},{elapsed}",trial-2,order.len());}
     previous=query;
    }
   }
  }
 }
}
'''
with tempfile.TemporaryDirectory(prefix='jellyfiche-search-cache-') as temp:
 temp=Path(temp)
 (temp/'before.rs').write_text(subprocess.check_output(['git','show',f'{baseline}:src/names.rs'],cwd=root,text=True))
 (temp/'after.rs').write_text((root/'crates/jellyfiche-core/src/names.rs').read_text())
 (temp/'main.rs').write_text(code)
 subprocess.run(['rustc','--edition=2024','-A','dead_code','-O',str(temp/'main.rs'),'-o',str(temp/'probe')],check=True)
 subprocess.run([temp/'probe'],check=True)
