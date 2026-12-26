import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { test } from 'node:test';
import ts from 'typescript';

const source = new URL('../', import.meta.url);

test('no text field lets macOS replace the names and search words typed into it', () => {
  let fields = 0;
  const missing = [];
  for (const name of readdirSync(source, { recursive: true }).filter(name => name.endsWith('.tsx'))) {
    const file = ts.createSourceFile(name, readFileSync(new URL(name.replaceAll('\\', '/'), source), 'utf8'), ts.ScriptTarget.Latest, true);
    const visit = node => {
      ts.forEachChild(node, visit);
      if (!ts.isJsxSelfClosingElement(node) && !ts.isJsxOpeningElement(node)) return;
      const value = attribute => node.attributes.properties.find(property => property.name?.getText() === attribute)?.initializer?.text;
      const tag = node.tagName.getText();
      if (tag !== 'textarea' && !(tag === 'input' && ['text', 'search'].includes(value('type') ?? 'text'))) return;
      fields += 1;
      if (value('autoCorrect') !== 'off') missing.push(`${name}:${file.getLineAndCharacterOfPosition(node.getStart()).line + 1}`);
    };
    visit(file);
  }
  assert.ok(fields > 0);
  assert.deepEqual(missing, [], 'Add autoCorrect="off" to these fields');
});
