"""Isolated production functions, optimized rustc, no GPU/startup latency claim.
Usage: python bench/hot-paths.py [baseline git revision]
Extracts unchanged function bodies from baseline/current sources; alternating
trials include real allocations and validate identical normalized names/rows.
"""
import csv, subprocess, tempfile, pathlib, sys, random
root=pathlib.Path(__file__).resolve().parents[1]
baseline=sys.argv[1] if len(sys.argv)>1 else '26f6c66941dc651d6499eee91699c2206ec7d779'
main=r'''
fn main() {
 let mode=std::env::args().nth(1).unwrap();
 if mode=="names" {
  let names:Vec<_>=(0..100_000).map(|i| std::ffi::OsString::from(format!("photo-{i:06}.JPEG"))).collect();
  let start=std::time::Instant::now(); let mut sum=0;
  for name in &names { let value=std::hint::black_box(base_name(std::hint::black_box(name))); sum+=value.len(); }
  println!("{},{}",start.elapsed().as_nanos(),sum);
 } else {
  let records=(0..50_000).map(|i| Record{path:PathBuf::from(format!("folder{:03}/file{i:05}.txt", i%100)),directory:false,size:i,link:false}).collect();
  let index=Index{source:PathBuf::new(),inode:1,records,CACHE};
  let start=std::time::Instant::now();let mut sum=0;
  for frame in 0..120 {
   let folder=PathBuf::from(format!("folder{:03}",frame/40));
   let rows=index.children(std::hint::black_box(&folder));
   assert_eq!(rows.len(),500);
   sum+=std::hint::black_box(&rows)[0].size;
  }
  println!("{},{}",start.elapsed().as_nanos(),sum);
 }
}
'''
with tempfile.TemporaryDirectory(prefix='jellyfiche-hot-paths-') as temp:
 builds={}
 for label in ('before','after'):
  def read(file):
   return subprocess.check_output(['git','show',f'{baseline}:{file}'],cwd=root,text=True) if label=='before' else (root/'crates/jellyfiche-core'/file).read_text()
  names=read('src/archive_input.rs');names=names[names.index('fn numeric('):names.index('pub fn plan(')]
  index=read('src/extract.rs');index=index[index.index('#[derive(Clone, Debug)]\npub struct Record'):index.index('/// Read names and metadata')]
  cache='children_cache: Default::default()' if 'children_cache' in index else ''
  code='#![allow(dead_code,unused_imports)]\nuse std::{ffi::{OsStr,OsString},path::{Path,PathBuf,Component}};\n'+names+index+main.replace('CACHE',cache)
  source=pathlib.Path(temp)/f'{label}.rs';source.write_text(code)
  binary=pathlib.Path(temp)/label
  subprocess.run(['rustc','--edition=2024','-O',str(source),'-o',str(binary)],check=True)
  builds[label]=binary
 writer=csv.writer(sys.stdout);writer.writerow(['workload','trial','build','nanoseconds','checksum'])
 rng=random.Random(641)
 for mode in ('names','archive-frames'):
  for trial in range(32):
   order=list(builds);rng.shuffle(order);results=[]
   for label in order:
    ns,checksum=subprocess.check_output([builds[label],mode],text=True).strip().split(',')
    results.append(checksum)
    if trial>=2:writer.writerow([mode,trial-2,label,ns,checksum])
   assert len(set(results))==1
