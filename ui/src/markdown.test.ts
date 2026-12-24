import { describe, expect, it } from 'vitest';
import { renderMarkdownSafe, slugifyHeading } from './markdown';

describe('renderMarkdownSafe', () => {
  it('renders GFM headings, tables, code blocks with copy buttons, and collects local images', () => {
    const md = [
      '# Ash Editor · 场景与渲染编辑器',
      '',
      '![预览图](./assets/preview.png)',
      '',
      '| 模块 | 说明 |',
      '| --- | --- |',
      '| 场景库 | 支持多图画廊 |',
      '',
      '```rust',
      'fn main() { println!("hi"); }',
      '```',
    ].join('\n');

    const res = renderMarkdownSafe(md);
    expect(res.html).toContain('<h1 id="ash-editor-场景与渲染编辑器">');
    expect(res.html).toContain('ap-md-table-wrap');
    expect(res.html).toContain('data-copy-idx="0"');
    expect(res.codeBlocks).toEqual(['fn main() { println!("hi"); }']);
    expect(res.localImages).toEqual(['./assets/preview.png']);
    expect(res.html).toContain('data-local-img="./assets/preview.png"');
  });

  it('strips HTML comments, escapes dangerous raw HTML, blocks javascript links, and turns remote badge images into clean pills', () => {
    const md = [
      '<!-- BrowserStack hidden note -->',
      '[![License](https://img.shields.io/badge/license-MIT-blue.svg)](https://example.com)',
      '<script>alert(1)</script>',
      '[bad](javascript:alert(1))',
    ].join('\n\n');

    const res = renderMarkdownSafe(md);
    expect(res.html).not.toContain('BrowserStack');
    expect(res.html).not.toContain('<script>');
    expect(res.html).toContain('&lt;script&gt;alert(1)&lt;/script&gt;');
    expect(res.html).toContain('ap-md-blocked-link');
    expect(res.html).toContain('ap-md-badge-link');
    expect(res.html).not.toContain('<img src="https://');
  });

  it('generates clean heading slugs for CJK and Latin titles', () => {
    expect(slugifyHeading('8 大工坊与顶层总纲（v5）')).toBe('8-大工坊与顶层总纲v5');
  });
});
