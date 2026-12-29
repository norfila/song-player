import assert from 'node:assert/strict';
import { test } from 'node:test';
import { normalizeSearch, rankSearch, searchText } from './power-search.ts';
const items = [
  { id:'next',label:'Nächster Titel',detail:'Wiedergabe',keywords:'weiter next',kind:'action' },
  { id:'repeat',label:'Nächsten Titel spielen',detail:'Wiederholung',kind:'action' },
  { id:'song',label:'Nächster Morgen',detail:'Künstler',kind:'track' },
];
test('search separates songs and actions and normalizes accents',()=>{ assert.equal(normalizeSearch('NÄCHSTER!'),'nachster');assert.deepEqual(rankSearch(items,'nächster').map(x=>x.item.id),['song']);assert.ok(rankSearch(items,'>nächster').every(x=>x.item.kind==='action')); });
test('minor typing errors find actions without matching unrelated text',()=>{assert.equal(rankSearch(items,'>nachstr')[0].item.id,'next');assert.equal(rankSearch(items,'>xxxxxxxx').length,0);});
test('learning reorders comparable results but cannot outrank exact matches',()=>{const now=1000;assert.equal(rankSearch(items,'>nächsten titel spielen',{'nachsten titel spielen|next':{count:1000,usedAt:now}},now)[0].item.id,'repeat');const results=rankSearch(items,'>titel',{'titel|repeat':{count:10,usedAt:now}},now);assert.equal(results[0].item.id,'repeat');});
test('disabled actions are not executable search results',()=>{assert.equal(rankSearch([{...items[0],disabled:true}],'>next').length,0);});
test('the kind of apostrophe, quote or dash does not matter in any search', () => {
  const same = [["Don't Stop", 'Don\u2019t Stop', 'Don\u2018t Stop', 'Don\u00B4t Stop'], ['"Heroes"', '\u201CHeroes\u201D', '\u201EHeroes\u201C', '\u00BBHeroes\u00AB'], ['Jay-Z', 'Jay\u2010Z', 'Jay\u2013Z', 'Jay\u2014Z']];
  for (const [typed, ...kinds] of same) for (const kind of kinds) {
    assert.ok(searchText(`1. ${kind} (Live)`, 'de').includes(searchText(typed, 'de')), kind);
    assert.ok(searchText(typed).includes(searchText(kind)), kind);
    assert.equal(normalizeSearch(kind), normalizeSearch(typed), kind);
  }
  assert.ok(!searchText('Dont Stop').includes(searchText("Don't")));
});
