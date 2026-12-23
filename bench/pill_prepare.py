import pathlib,subprocess,os,json,statistics
import argparse
parser=argparse.ArgumentParser(description='Interleaved thumbnail preparation timings; no GPU/presentation claim.')
parser.add_argument('--baseline', type=pathlib.Path, required=True)
parser.add_argument('--current', type=pathlib.Path, default=pathlib.Path('target/release/jellyfiche'))
parser.add_argument('--output', type=pathlib.Path, required=True)
args=parser.parse_args()
root=pathlib.Path(__file__).resolve().parents[1]
env=dict(os.environ,JELLYFICHE_PRIVATE='1')
rows=[]
for i in range(20):
 for version in (['before','after'] if i%2==0 else ['after','before']):
  exe=str((args.baseline if version=='before' else args.current).resolve())
  r=subprocess.run([exe,'--measure-tile',str(root/'tests/fixtures/red.png')],capture_output=True,text=True,env=env,timeout=5,check=True)
  total,prepare,w,h=map(int,r.stdout.split());rows.append(dict(trial=i,version=version,total_us=total,prepare_us=prepare,width=w,height=h))
result={'fixture':'tests/fixtures/red.png','metric':'Pictures::from_pixels CPU preparation wall time; excludes decoding; includes center crop/resizes and after-only cached frost; process per trial; warm filesystem; no GPU/presentation measurement','trials':rows}
args.output.write_text(json.dumps(result,indent=2)+'\n')
for version in ['before','after']:
 values=[r['prepare_us'] for r in rows if r['version']==version]
 print(version, 'median us',statistics.median(values),'min',min(values),'max',max(values))
