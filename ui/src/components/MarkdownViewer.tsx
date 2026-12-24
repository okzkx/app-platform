import React, { useEffect, useMemo, useRef } from 'react';
import { renderMarkdownSafe } from '../markdown';
import type { AppPlatformTransport } from '../transport';

interface MarkdownViewerProps {
  appId: string;
  content: string;
  isPlainText?: boolean;
  transport: AppPlatformTransport;
  onNotify?: (msg: string, tone?: 'info' | 'ok' | 'error') => void;
  onOpenLocalHref?: (relativeHref: string) => void;
}

export const MarkdownViewer: React.FC<MarkdownViewerProps> = ({
  appId,
  content,
  isPlainText = false,
  transport,
  onNotify,
  onOpenLocalHref,
}) => {
  const containerRef = useRef<HTMLDivElement>(null);

  const rendered = useMemo(() => {
    if (isPlainText) {
      return { html: '', codeBlocks: [] as string[], localImages: [] as string[] };
    }
    return renderMarkdownSafe(content);
  }, [content, isPlainText]);

  // 异步通过纯 Rust 安全通道加载 README 中的同目录相对图片为 data URL
  useEffect(() => {
    if (isPlainText || rendered.localImages.length === 0) return;
    const root = containerRef.current;
    if (!root) return;

    let cancelled = false;
    for (const relSrc of rendered.localImages) {
      void transport
        .readAppReadmeAsset(appId, relSrc)
        .then((asset) => {
          if (cancelled || !containerRef.current) return;
          const imgs = containerRef.current.querySelectorAll<HTMLImageElement>('img[data-local-img]');
          for (const img of imgs) {
            if (img.getAttribute('data-local-img') !== relSrc) continue;
            img.classList.remove('is-loading');
            if (asset.found && asset.dataUrl) {
              img.src = asset.dataUrl;
            } else {
              img.classList.add('is-missing');
            }
          }
        })
        .catch(() => {
          if (cancelled || !containerRef.current) return;
          const imgs = containerRef.current.querySelectorAll<HTMLImageElement>('img[data-local-img]');
          for (const img of imgs) {
            if (img.getAttribute('data-local-img') !== relSrc) continue;
            img.classList.remove('is-loading');
            img.classList.add('is-missing');
          }
        });
    }

    return () => {
      cancelled = true;
    };
  }, [appId, isPlainText, rendered, transport]);

  const handleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    const target = e.target as HTMLElement | null;
    if (!target) return;

    const copyBtn = target.closest<HTMLButtonElement>('button[data-copy-idx]');
    if (copyBtn) {
      e.preventDefault();
      const idx = Number(copyBtn.getAttribute('data-copy-idx'));
      const snippet = rendered.codeBlocks[idx];
      if (typeof snippet === 'string' && navigator.clipboard?.writeText) {
        void navigator.clipboard
          .writeText(snippet)
          .then(() => {
            const orig = copyBtn.textContent;
            copyBtn.textContent = '已复制';
            window.setTimeout(() => {
              if (copyBtn.textContent === '已复制') copyBtn.textContent = orig || '复制';
            }, 1400);
            onNotify?.('已复制代码片段到剪贴板', 'ok');
          })
          .catch(() => {
            onNotify?.('复制失败，请手动选中复制', 'error');
          });
      }
      return;
    }

    const anchor = target.closest<HTMLAnchorElement>('a.ap-md-anchor-link');
    if (anchor) {
      e.preventDefault();
      const rawId = (anchor.getAttribute('href') || '').replace(/^#/, '');
      if (rawId && containerRef.current) {
        const heading = Array.from(
          containerRef.current.querySelectorAll<HTMLElement>('h1,h2,h3,h4,h5,h6'),
        ).find((el) => el.id === rawId);
        heading?.scrollIntoView({ behavior: 'smooth', block: 'start' });
      }
      return;
    }

    const localLink = target.closest<HTMLAnchorElement>('a[data-local-href]');
    if (localLink) {
      e.preventDefault();
      const rel = localLink.getAttribute('data-local-href') || '';
      if (rel) {
        onOpenLocalHref?.(rel);
      }
    }
  };

  if (isPlainText) {
    return (
      <pre className="ap-md-plain ap-mono" aria-label="README 纯文本介绍">
        {content}
      </pre>
    );
  }

  return (
    <div
      ref={containerRef}
      className="ap-md"
      aria-label="README 应用介绍正文"
      onClick={handleClick}
      dangerouslySetInnerHTML={{ __html: rendered.html }}
    />
  );
};
