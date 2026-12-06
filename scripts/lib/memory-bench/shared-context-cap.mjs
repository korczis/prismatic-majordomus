import {createHash} from 'node:crypto';
// Appendix B formats each memory as '- ' + text, separated by newlines. Charge its
// exact UTF-8 bytes, not a byte/4 estimate of tokens. Do not cut a UTF-8 code point.
export function capBlocks(blocks,limit){
  if(!Number.isSafeInteger(limit)||limit<2||limit>65536)throw Error('invalid byte cap');
  const kept=[];let used=0;
  for(const block of blocks){const overhead=kept.length?3:2;let remaining=limit-used-overhead;if(remaining<=0)break;
    if(typeof block.text!=='string')throw Error('missing block text');if(!block.text)continue;
    let text='';for(const cp of block.text){const n=Buffer.byteLength(cp);if(n>remaining)break;text+=cp;remaining-=n;}
    if(!text)break;kept.push({...block,text});used+=overhead+Buffer.byteLength(text);if(text.length!==block.text.length)break;
  }return {kept,used};
}
export function withCap(adapter,limit){return {...adapter,async open(scenario){const s=await adapter.open(scenario);return {...s,async read(q){const r=await s.read(q);const {kept,used}=capBlocks(r.memories,limit);return {...r,memories:kept,trace:{native:r.trace??null,cap:{rule:'appendix-b-utf8-prefix/v1',bytes:limit,used,returned:r.memories.length,kept:kept.length,context_sha256:createHash('sha256').update(kept.map(b=>'- '+b.text).join('\n')).digest('hex')}}};}};}};}
