// Local opt-in only. Probe starts a process but does not pay for model calls. Run uses the same synthesiser and judge as memory-bench.
import fs from 'node:fs'; import path from 'node:path'; import os from 'node:os';
import {createHash,randomUUID} from 'node:crypto'; import {createRequire} from 'node:module'; import {execFileSync} from 'node:child_process'; import {fileURLToPath} from 'node:url';
import {externalMemory} from './lib/memory-bench/external-mcp.mjs';
import {runSuite} from './lib/memory-bench/run.mjs'; import {loadPrompts} from './lib/memory-bench/prompts.mjs'; import {claudeTransport} from './lib/memory-bench/llm.mjs'; import {loadSuite} from './lib/memory-bench/dataset.mjs';
const root=fileURLToPath(new URL('../',import.meta.url)); const hash=x=>createHash('sha256').update(x).digest('hex');
async function main(){
 const [op,cfg,dir,suite,out,scope]=process.argv.slice(2);
 if(!cfg || !['probe','run'].includes(op)) throw Error('usage: probe LOCAL.json | run LOCAL.json DATASET end_to_end|splitwise OUTDIR SCENARIO_ID|ALL');
 const conf=fs.readFileSync(cfg); const p=JSON.parse(conf); const bin=fs.realpathSync(p.command);
 if(!path.isAbsolute(p.command)||!Array.isArray(p.args)||!p.args.some(a=>a.includes('{dir}'))||!p.isolated_profile_verified || hash(fs.readFileSync(bin))!==p.command_sha256) throw Error('require pinned executable and verified disposable {dir} profile; never use a personal store');
 const req=createRequire(path.join(path.resolve(p.sdk_root||root),'package.json')); const {Client}=req('@modelcontextprotocol/sdk/client/index.js');const {StdioClientTransport}=req('@modelcontextprotocol/sdk/client/stdio.js');
 async function openIsolated(){const home=fs.mkdtempSync(path.join(os.tmpdir(),'memory-ncm-')); const c=new Client({name:'majordomus-memory-bench',version:'1'},{capabilities:{}});
  const close=async()=>{try{await c.close();}finally{fs.rmSync(home,{recursive:true,force:true});}};
  try {const transport=new StdioClientTransport({command:bin,args:p.args.map(a=>a.replaceAll('{dir}',home)),cwd:home,env:{PATH:process.env.PATH||'',HOME:home,USERPROFILE:home,XDG_DATA_HOME:home,XDG_CONFIG_HOME:home},stderr:'ignore'});await c.connect(transport);return {client:c,close};}catch(e){await close();throw e;}}
 if(op==='probe'){const s=await openIsolated();try{const tools=[];let cursor;const seen=new Set();do{const page=await s.client.listTools(cursor?{cursor}:{});tools.push(...page.tools.map(t=>({name:t.name,inputSchema:t.inputSchema})));cursor=page.nextCursor;if(cursor&&seen.has(cursor))throw Error('cyclic tools cursor');seen.add(cursor);}while(cursor);console.log(JSON.stringify({server:s.client.getServerVersion(),tools},null,2));}finally{await s.close();}return;}
 if(process.env.MEMORY_BENCH_ALLOW_MODEL_CALLS!=='1'||!dir||!out||!scope||!['end_to_end','splitwise'].includes(suite)) throw Error('run requires explicit scope and MEMORY_BENCH_ALLOW_MODEL_CALLS=1; model calls may cost money');
 const m=JSON.parse(fs.readFileSync(path.join(root,'.ai/repo/benchmarks/memory/methodology.json')));const git=(cwd,...args)=>execFileSync('git',['-C',cwd,...args],{encoding:'utf8'}).trim();
 if(git(dir,'rev-parse','HEAD')!==m.dataset.commit||git(dir,'status','--porcelain'))throw Error('dirty or unpinned dataset');
 const only=scope==='ALL'?null:[scope];if(only&&!loadSuite(dir,suite).some(s=>s.id===scope))throw Error('unknown scenario');
 const adapter=externalMemory({openIsolated,mapping:p.mapping,expected:p.expected}); const witness='isolated-'+randomUUID();
 const left=await adapter.open();let right;try{right=await adapter.open();await left.write(1,witness); const text=r=>r.memories.map(x=>x.text).join('\n');if(!text(await left.read(witness)).includes(witness)||text(await right.read(witness)).includes(witness))throw Error('isolation/read-after-write probe failed; no model calls made');}finally{try{await right?.close();}finally{await left.close();}}
 const prompts=loadPrompts(fs.readFileSync(path.join(dir,'end_to_end','README.md'),'utf8'));
 const r=await runSuite({root:dir,suite,adapter,transport:claudeTransport(),models:m.models,prompts,scenarioConcurrency:1,concurrency:1,only});
 r.methodology_version=m.version; r.dataset={repository:m.dataset.repository,commit:m.dataset.commit};r.external={schema:'external-memory-probe/v1',server:p.expected,command_sha256:p.command_sha256,config_sha256:hash(conf),runner_commit:git(root,'rev-parse','HEAD'),runner_dirty:Boolean(git(root,'status','--porcelain')),track:'diagnostic-native-context',publishable:false};
 const dest=path.resolve(out);const d=fs.realpathSync(fs.mkdirSync(dest,{recursive:true,mode:0o700})||dest);const actual=fs.realpathSync(dest);if(actual===fs.realpathSync(root)||actual.startsWith(fs.realpathSync(root)+path.sep))throw Error('choose a private output directory outside this repository');const file=path.join(actual,r.run_id+'.json');fs.writeFileSync(file,JSON.stringify(r,null,2)+'\n',{mode:0o600,flag:'wx'});console.log(file);
}
main().catch(e=>{console.error('memory-external: '+e.message);process.exitCode=2;});
