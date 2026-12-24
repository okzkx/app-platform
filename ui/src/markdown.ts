import { Marked, type Tokens } from 'marked';

export interface RenderedMarkdown {
  html: string;
  codeBlocks: string[];
  localImages: string[];
}

export function escapeHtml(raw: string): string {
  return raw
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

function isSafeExternalUrl(href: string): boolean {
  return /^https?:\/\//i.test(href) || /^mailto:/i.test(href);
}

function isDataImageUrl(src: string): boolean {
  return /^data:image\/[a-z0-9.+-]+;base64,/i.test(src);
}

const CJK_PUNCT_RE = /[，。：；！？（）【】《》「」、·“”‘’—]/g;

export function slugifyHeading(rawText: string): string {
  const stripped = rawText
    .replace(/!\[([^\]]*)\]\([^)]*\)/g, '$1')
    .replace(/\[([^\]]+)\]\([^)]*\)/g, '$1')
    .replace(/[`*~]/g, '')
    .trim();

  let out = '';
  let lastDash = false;
  for (const ch of stripped) {
    if (/\s/.test(ch) || ch === '-') {
      if (out.length > 0 && !lastDash) {
        out += '-';
        lastDash = true;
      }
    } else if (/^[a-zA-Z0-9_]$/.test(ch)) {
      out += ch.toLowerCase();
      lastDash = false;
    } else if (ch.charCodeAt(0) > 127 && !CJK_PUNCT_RE.test(ch)) {
      CJK_PUNCT_RE.lastIndex = 0;
      out += ch;
      lastDash = false;
    } else {
      CJK_PUNCT_RE.lastIndex = 0;
    }
  }

  return out.replace(/^-+|-+$/g, '') || 'section';
}

/**
 * 安全 GFM Markdown 渲染器（供应用介绍页展示 README）：
 * - 剥离 HTML 注释并转义原始 HTML 标签防 XSS；
 * - 拦截 `javascript:` / `vbscript:` / 危险 `data:` 协议；
 * - 本地相对图片记录进 `localImages` 供后端安全转 `data:` URL 加载；
 * - 远程图片在离线 CSP 下降级为精巧徽标，杜绝裂图与嵌套 `<a>`。
 */
export function renderMarkdownSafe(markdownText: string): RenderedMarkdown {
  const codeBlocks: string[] = [];
  const localImages: string[] = [];
  const slugCounts = new Map<string, number>();
  const marked = new Marked({ gfm: true, breaks: false });

  marked.use({
    renderer: {
      html(token: Tokens.HTML | Tokens.Tag) {
        const text = token.text || '';
        const trimmed = text.trim();
        if (/^<!--[\s\S]*-->$/.test(trimmed)) return '';
        if (/^<br\s*\/?>$/i.test(trimmed)) return '<br />';
        if (/^<hr\s*\/?>$/i.test(trimmed)) return '<hr />';
        return `<span class="ap-md-raw-html">${escapeHtml(text)}</span>`;
      },

      code(token: Tokens.Code) {
        const idx = codeBlocks.length;
        codeBlocks.push(token.text);
        const lang = (token.lang || '').trim().split(/\s+/)[0] || '';
        const label = lang || 'text';
        return (
          `<div class="ap-md-code-card">` +
          `<div class="ap-md-code-header">` +
          `<span class="ap-md-code-lang">${escapeHtml(label)}</span>` +
          `<button type="button" class="ap-md-code-copy" data-copy-idx="${idx}" title="复制代码">复制</button>` +
          `</div>` +
          `<pre class="ap-md-code-pre"><code>${escapeHtml(token.text)}</code></pre>` +
          `</div>`
        );
      },

      table(token: Tokens.Table) {
        let headerHtml = '<tr>';
        for (let i = 0; i < token.header.length; i += 1) {
          const cell = token.header[i];
          const align = token.align[i];
          const alignAttr = align ? ` style="text-align:${align}"` : '';
          headerHtml += `<th${alignAttr}>${this.parser.parseInline(cell.tokens)}</th>`;
        }
        headerHtml += '</tr>';

        let bodyHtml = '';
        for (const row of token.rows) {
          bodyHtml += '<tr>';
          for (let i = 0; i < row.length; i += 1) {
            const cell = row[i];
            const align = token.align[i];
            const alignAttr = align ? ` style="text-align:${align}"` : '';
            bodyHtml += `<td${alignAttr}>${this.parser.parseInline(cell.tokens)}</td>`;
          }
          bodyHtml += '</tr>';
        }
        return `<div class="ap-md-table-wrap"><table><thead>${headerHtml}</thead><tbody>${bodyHtml}</tbody></table></div>`;
      },

      link(token: Tokens.Link) {
        const href = (token.href || '').trim();
        const titleAttr = token.title ? ` title="${escapeHtml(token.title)}"` : '';

        // 处理常见 README 徽章语法 `[![Badge](https://...)](https://...)`，避免生成嵌套 <a>
        const onlyRemoteImg =
          token.tokens.length === 1 &&
          token.tokens[0]?.type === 'image' &&
          /^https?:\/\//i.test(String((token.tokens[0] as Tokens.Image).href || '').trim());

        const body = onlyRemoteImg
          ? escapeHtml(
              ((token.tokens[0] as Tokens.Image).text || '').trim() ||
                href.replace(/^https?:\/\//i, ''),
            )
          : this.parser.parseInline(token.tokens);

        if (!href) return body;
        if (href.startsWith('#')) {
          return `<a href="${escapeHtml(href)}" class="ap-md-anchor-link"${titleAttr}>${body}</a>`;
        }
        if (isSafeExternalUrl(href)) {
          const cls = onlyRemoteImg ? 'ap-md-badge-link' : 'ap-md-ext-link';
          return `<a href="${escapeHtml(href)}" data-external-href="${escapeHtml(href)}" class="${cls}" target="_blank" rel="noreferrer"${titleAttr}>${body}</a>`;
        }
        if (/^(javascript|vbscript|data):/i.test(href)) {
          return `<span class="ap-md-blocked-link">${body}</span>`;
        }
        return `<a href="#" data-local-href="${escapeHtml(href)}" class="ap-md-local-link"${titleAttr}>${body}</a>`;
      },

      image(token: Tokens.Image) {
        const src = (token.href || '').trim();
        const alt = escapeHtml((token.text || '').trim());
        const titleAttr = token.title ? ` title="${escapeHtml(token.title)}"` : '';
        if (!src) return '';
        if (isDataImageUrl(src)) {
          return `<img src="${escapeHtml(src)}" alt="${alt}"${titleAttr} class="ap-md-img" />`;
        }
        if (/^https?:\/\//i.test(src)) {
          return `<span class="ap-md-img-badge" title="${escapeHtml(src)}">${alt || '外部图片'}</span>`;
        }
        if (/^(javascript|vbscript|data):/i.test(src)) {
          return '';
        }
        if (!localImages.includes(src)) {
          localImages.push(src);
        }
        return `<img data-local-img="${escapeHtml(src)}" alt="${alt}"${titleAttr} class="ap-md-img is-loading" />`;
      },

      heading(token: Tokens.Heading) {
        const depth = token.depth;
        const body = this.parser.parseInline(token.tokens);
        const baseSlug = slugifyHeading(token.text || '');
        const count = (slugCounts.get(baseSlug) ?? 0) + 1;
        slugCounts.set(baseSlug, count);
        const slug = count === 1 ? baseSlug : `${baseSlug}-${count}`;
        return `<h${depth} id="${escapeHtml(slug)}">${body}</h${depth}>`;
      },
    },
  });

  const html = marked.parse(markdownText || '', { async: false }) as string;
  return { html, codeBlocks, localImages };
}
