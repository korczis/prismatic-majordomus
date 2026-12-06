// An external provider sees only an operation and its current text. The local operator
// supplies an isolated client factory: never attach this adapter to a personal memory.
import { createHash, randomUUID } from 'node:crypto';
import fs from 'node:fs';
import path from 'node:path';
import { performance } from 'node:perf_hooks';
const hash = s => createHash('sha256').update(s).digest('hex');
const MAPPING_KEYS = ['writeTool', 'writeField', 'readTool', 'readField'];

// The operator's local launcher configuration (docs/MEMORY-PAIRED-REPLAY.md), refused before
// anything is written unless it names one provider completely: an absolute, existing, pinned
// launcher; a disposable {dir} profile the operator verified; the server identity probe
// reported; and an explicit tool mapping. Returns the parsed configuration and the launcher.
export function providerConfig(bytes) {
  const missing = (what) => {
    throw Error(`missing provider: ${what}`);
  };
  let p;
  try {
    p = JSON.parse(bytes);
  } catch {
    missing('the configuration is not JSON');
  }
  if (!p || typeof p.command !== 'string' || !path.isAbsolute(p.command)) {
    missing('command must be the absolute path of the launcher');
  }
  let bin;
  try {
    bin = fs.realpathSync(p.command);
  } catch {
    missing('the launcher does not exist');
  }
  if (!p.expected?.name || !p.expected?.version) {
    missing('pinned server identity required (expected.name and expected.version, from probe)');
  }
  if (!MAPPING_KEYS.every((k) => typeof p.mapping?.[k] === 'string' && p.mapping[k].length)) {
    missing(`explicit tool mapping required (${MAPPING_KEYS.join(', ')})`);
  }
  if (!Array.isArray(p.args) || !p.args.some((a) => typeof a === 'string' && a.includes('{dir}'))
    || p.isolated_profile_verified !== true || hash(fs.readFileSync(bin)) !== p.command_sha256) {
    throw Error('require pinned executable and verified disposable {dir} profile; never use a personal store');
  }
  return { p, bin };
}

export function externalMemory({openIsolated, mapping, expected, name='biocortex-ncm'}) {
  const keys=MAPPING_KEYS;
  if (!keys.every(k=>typeof mapping?.[k]==='string' && mapping[k].length) || !expected?.name || !expected.version) throw Error('explicit tool mapping and pinned server identity required');
  return {name,kind:'external-mcp',description:'Raw context from an isolated MCP memory',async open() {
    // Deliberately do not accept scenario, labels, future writes or their identifiers.
    const instance=await openIsolated(randomUUID()); const c=instance.client;
    try {
      const info=c.getServerVersion();
      if(info?.name!==expected.name || info.version!==expected.version) throw Error('external MCP identity mismatch');
      const tools=[]; let cursor; const seen=new Set();
      do {const p=await c.listTools(cursor?{cursor}:{}); tools.push(...p.tools); cursor=p.nextCursor; if(cursor && seen.has(cursor)) throw Error('cyclic tools cursor'); seen.add(cursor);} while(cursor);
      for(const [tool,field] of [[mapping.writeTool,mapping.writeField],[mapping.readTool,mapping.readField]]) {
        const s=tools.find(t=>t.name===tool)?.inputSchema;
        if(!s || s.properties?.[field]?.type!=='string' || (s.required||[]).some(k=>k!==field)) throw Error('unsupported tool schema: '+tool);
      }
      async function invoke(tool,field,text) {const r=await c.callTool({name:tool,arguments:{[field]:text}}); if(r.isError) throw Error('MCP tool failed: '+tool); return r;}
      return {async write(seq,text) {const t=performance.now();await invoke(mapping.writeTool,mapping.writeField,text);return {latency_ms:performance.now()-t};},
        async read(query) {const t=performance.now();const r=await invoke(mapping.readTool,mapping.readField,query);
          if(!Array.isArray(r.content) || r.content.some(x=>x.type!=='text' || typeof x.text!=='string')) throw Error('unsupported result format; refuse silent conversion');
          const memories=r.content.filter(x=>x.text.length).map(x=>({seq:null,text:x.text}));
          return {memories,latency_ms:performance.now()-t,trace:{format:'opaque-mcp-text-blocks',context_sha256:hash(JSON.stringify(memories.map(m=>m.text)))}};
        },close:()=>instance.close()};
    } catch(e) {await instance.close();throw e;}
  }};
}
