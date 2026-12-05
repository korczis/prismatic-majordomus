// Local opt-in. Usage: probe CFG | run|pair CFG DATASET SUITE PRIVATE_OUT SCENARIO|ALL
// | verify JOB_DIR... See docs/MEMORY-PAIRED-REPLAY.md.
import fs from 'node:fs'; import path from 'node:path'; import os from 'node:os';
import {createHash,randomUUID} from 'node:crypto'; import {createRequire} from 'node:module'; import {execFileSync} from 'node:child_process'; import {fileURLToPath} from 'node:url';
import {externalMemory,providerConfig} from './lib/memory-bench/external-mcp.mjs';import {withCap} from './lib/memory-bench/shared-context-cap.mjs';
import {runSuite} from './lib/memory-bench/run.mjs'; import {loadPrompts} from './lib/memory-bench/prompts.mjs'; import {claudeTransport} from './lib/memory-bench/llm.mjs'; import {loadSuite} from './lib/memory-bench/dataset.mjs';import {adapters} from './lib/memory-bench/adapters.mjs';
import {authorize,budgetFromEnv,callBudget,pricesFromRuns} from './lib/memory-bench/budget.mjs';
import {codeDigest,failuresOf,freezePlan,jobWriter,planQuestions,playerFile,receiptOf,savePair,stampRun} from './lib/memory-bench/paired-job.mjs';
import {verifyJobs} from './lib/memory-bench/paired-verify.mjs';
const root=fileURLToPath(new URL('../',import.meta.url));const hash=x=>createHash('sha256').update(x).digest('hex');const fail=s=>{throw Error(s)};const git=(cwd,...a)=>execFileSync('git',['-C',cwd,...a],{encoding:'utf8'}).trim();
const USAGE='usage: probe LOCAL.json | run|pair LOCAL.json DATASET end_to_end|splitwise OUTDIR SCENARIO_ID|ALL | verify JOB_DIR... [--expect-receipt SHA256] [--dataset DIR] [--native PATH] [--config LOCAL.json]';
function integer(v,min,max,label){const n=Number(v);if(!Number.isSafeInteger(n)||n<min||n>max)fail('invalid '+label);return n;}

// The stdio client of the pinned launcher, each process in a fresh disposable profile.
function isolatedFactory(p,bin){
 const req=createRequire(path.join(path.resolve(p.sdk_root||root),'package.json'));const {Client}=req('@modelcontextprotocol/sdk/client/index.js');const {StdioClientTransport}=req('@modelcontextprotocol/sdk/client/stdio.js');
 return async function openIsolated(){const home=fs.mkdtempSync(path.join(os.tmpdir(),'memory-ncm-'));const c=new Client({name:'majordomus-memory-bench',version:'1'},{capabilities:{}});
  const close=async()=>{try{await c.close();}finally{fs.rmSync(home,{recursive:true,force:true});}};
  try{await c.connect(new StdioClientTransport({command:bin,args:p.args.map(a=>a.replaceAll('{dir}',home)),cwd:home,env:{PATH:process.env.PATH||'',HOME:home,USERPROFILE:home,XDG_DATA_HOME:home,XDG_CONFIG_HOME:home},stderr:'ignore'}));return {client:c,close};}catch(e){await close();throw e;}};
}

function readConfig(cfg){let bytes;try{bytes=fs.readFileSync(cfg);}catch{fail('missing provider: no launcher configuration at the given path');}return {conf:bytes,...providerConfig(bytes)};}

async function probe(cfg){const {p,bin}=readConfig(cfg);const s=await isolatedFactory(p,bin)();try{const tools=[];let cursor;const seen=new Set();do{const page=await s.client.listTools(cursor?{cursor}:{});tools.push(...page.tools.map(t=>({name:t.name,inputSchema:t.inputSchema})));cursor=page.nextCursor;if(cursor&&seen.has(cursor))fail('cyclic tools cursor');seen.add(cursor);}while(cursor);console.log(JSON.stringify({server:s.client.getServerVersion(),tools},null,2));}finally{await s.close();}}

// verify JOB_DIR...: exit 0 with a summary when every job holds, else exit 4 with one finding per line.
function verify(args){
 const flags={'--expect-receipt':'expectReceipt','--dataset':'dataset','--native':'native','--config':'config'};const opts={};const dirs=[];
 for(let i=0;i<args.length;i+=1){const a=args[i];if(flags[a]){if(!args[i+1])fail(USAGE);opts[flags[a]]=args[i+1];i+=1;}else if(a.startsWith('--'))fail(USAGE);else dirs.push(a);}
 if(!dirs.length)fail(USAGE);for(const d of dirs)if(!fs.existsSync(d)||!fs.statSync(d).isDirectory())fail('not a job directory: '+d);
 const r=verifyJobs(dirs,opts);
 if(r.findings.length){process.stdout.write(r.findings.map(f=>f+'\n').join(''));process.exitCode=4;return;}
 process.stdout.write(JSON.stringify({verified:true,notes:r.notes,jobs:r.jobs},null,2)+'\n');
}

// run|pair: every refusal comes before anything is read from the launcher or written anywhere.
async function launch(op,[cfg,dir,suite,out,scope]){
 if(process.env.MEMORY_BENCH_ALLOW_MODEL_CALLS!=='1'||!dir||!out||!scope||!['end_to_end','splitwise'].includes(suite))fail('run requires explicit scope and MEMORY_BENCH_ALLOW_MODEL_CALLS=1; model calls may cost money');
 const {maxCalls,maxUsd}=budgetFromEnv(process.env);const repeats=integer(process.env.MEMORY_BENCH_REPEATS||1,1,9,'repeats');const limit=integer(process.env.MEMORY_BENCH_LIMIT_BYTES||2048,2,65536,'context bytes');
 const {conf,p,bin}=readConfig(cfg);
 const m=JSON.parse(fs.readFileSync(path.join(root,'.ai/repo/benchmarks/memory/methodology.json')));if(git(dir,'rev-parse','HEAD')!==m.dataset.commit||git(dir,'status','--porcelain'))fail('dirty or unpinned dataset');
 const only=scope==='ALL'?null:[scope];const selected=loadSuite(dir,suite).filter(s=>!only||only.includes(s.id));if(!selected.length)fail('unknown scenario');
 const questions=planQuestions(selected);const sides=op==='pair'?2:1;const calls={};for(const model of [m.models.synthesis,m.models.judge])calls[model]=(calls[model]??0)+questions.length*repeats*sides;
 const {prices,basis}=pricesFromRuns(path.join(root,'.ai/repo/benchmarks/memory/runs'),m.version,Object.keys(calls));const budget=authorize({calls,maxCalls,maxUsd,prices,basis});
 const checkout=fs.realpathSync(root);const dest=path.resolve(out);const inside=d=>d===checkout||d.startsWith(checkout+path.sep);if(inside(dest))fail('choose a private output directory outside this repository');fs.mkdirSync(dest,{recursive:true,mode:0o700});const real=fs.realpathSync(dest);if(inside(real))fail('private directory resolves inside checkout');
 const openIsolated=isolatedFactory(p,bin);
 const nativePath=op==='pair'?fs.realpathSync(process.env.MAJORDOMUS_BIN||fail('set MAJORDOMUS_BIN to the tested executable')):null;const nativeId=nativePath?{sha256:hash(fs.readFileSync(nativePath)),version:execFileSync(nativePath,['--version'],{encoding:'utf8'}).trim()}:null;
 const job=fs.mkdtempSync(path.join(real,'pair-'));const save=jobWriter(job);
 const prompts=loadPrompts(fs.readFileSync(path.join(dir,'end_to_end','README.md'),'utf8'));
 const spend=callBudget({maxCalls,maxUsd,prices});const base=claudeTransport({budget:spend});let used=0;const transport={...base,call:(...a)=>{if(++used>maxCalls)fail('transport call cap');return base.call(...a);}};
 const work=fs.mkdtempSync(path.join(os.tmpdir(),'paired-native-'));
 try{
  const external=externalMemory({openIsolated,mapping:p.mapping,expected:p.expected});const native=op==='pair'?adapters({majordomus:nativePath,workRoot:work,transport,structuredModel:m.models.structured_store,costRule:m.cost_rule})['majordomus-recall-512']:null;const both=op==='pair'?[native,external]:[external];
  const plan=freezePlan({op,suite,scope,repeats,bytes:limit,nativeAdapter:op==='pair'?native.name:null,plannedCalls:questions.length*2*repeats*sides,budget,methodology:m,prompts:prompts.sha256,runner:git(root,'rev-parse','HEAD'),dirty:Boolean(git(root,'status','--porcelain')),external:p.expected,launcherSha:p.command_sha256,configSha:hash(conf),native:nativeId,players:both.map(a=>({name:a.name,kind:a.kind})),scenarios:selected,questions,code:codeDigest(root),created:new Date().toISOString()});
  const plan_sha256=save('plan.json',plan);console.log('private artifacts: '+job);console.error(`budget: at most ${maxCalls} attempts, ${maxUsd===null?'no dollar cap':'$'+maxUsd}; upper estimate ${budget.estimated_upper_usd} (${basis})`);
  const witness='isolated-'+randomUUID();const left=await external.open();let right;try{right=await external.open();await left.write(1,witness);const text=r=>r.memories.map(x=>x.text).join('\n');if(!text(await left.read(witness)).includes(witness)||text(await right.read(witness)).includes(witness))fail('isolation/read-after-write probe failed; no model calls made');}finally{try{await right?.close();}finally{await left.close();}}
  const records=[];let failures=0;
  for(let i=0;i<repeats;i++){const order=i%2?[...both].reverse():both;const found=new Map();for(const a of order){const r=await runSuite({root:dir,suite,adapter:op==='pair'?withCap(a,limit):a,transport,models:m.models,prompts,scenarioConcurrency:1,concurrency:1,only});stampRun(r,{methodology:m,planSha:plan_sha256,repeat:i+1,bytes:plan.bytes});const name=playerFile(i+1,a.name);records.push({file:name,sha256:save(name,r)});found.set(a.name,r);failures+=failuresOf(r);}
   if(op==='pair')savePair(save,i+1,both.map(a=>found.get(a.name)));}
  save('receipt.json',receiptOf({planSha:plan_sha256,records,calls:used,failures,budget:spend.ledger()}));if(failures)process.exitCode=3;
 }finally{fs.rmSync(work,{force:true,recursive:true});}
}

async function main(){
 const [op,...args]=process.argv.slice(2);
 if(op==='verify')return verify(args);
 if(!args[0]||!['probe','run','pair'].includes(op))fail(USAGE);
 if(op==='probe')return probe(args[0]);
 return launch(op,args);
}
main().catch(e=>{console.error('memory-external: '+e.message);process.exitCode=2;});
