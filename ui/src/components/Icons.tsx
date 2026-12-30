import React from 'react';

interface IconProps {
  size?: number;
  className?: string;
}

export const IconSidebar: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <rect x="1.5" y="2.5" width="13" height="11" rx="2" stroke="currentColor" strokeWidth="1.3" />
    <line x1="6" y1="2.5" x2="6" y2="13.5" stroke="currentColor" strokeWidth="1.3" />
  </svg>
);

export const IconWorkbench: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <rect x="2" y="2" width="5" height="5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
    <rect x="9" y="2" width="5" height="5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
    <rect x="2" y="9" width="5" height="5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
    <rect x="9" y="9" width="5" height="5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
  </svg>
);

export const IconActivity: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M1.5 8.5H4.2L6.1 3.2L9.4 12.8L11.5 8.5H14.5"
      stroke="currentColor"
      strokeWidth="1.35"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconOverview: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <rect x="2" y="2.5" width="12" height="4" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
    <rect x="2" y="9" width="5.2" height="4.5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
    <rect x="8.8" y="9" width="5.2" height="4.5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
  </svg>
);

export const IconPlus: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path d="M8 3V13M3 8H13" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
  </svg>
);

export const IconRefresh: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M13 8a5 5 0 1 1-1.4-3.5M13 2.8v2.6h-2.6"
      stroke="currentColor"
      strokeWidth="1.35"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconSearch: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <circle cx="7.2" cy="7.2" r="4.5" stroke="currentColor" strokeWidth="1.35" />
    <path d="M10.7 10.7L13.8 13.8" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" />
  </svg>
);

export const IconFolder: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M2 4.2C2 3.54 2.54 3 3.2 3H6.3L7.7 4.5H12.8C13.46 4.5 14 5.04 14 5.7V11.8C14 12.46 13.46 13 12.8 13H3.2C2.54 13 2 12.46 2 11.8V4.2Z"
      stroke="currentColor"
      strokeWidth="1.3"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconPin: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M5.5 2.5h5l-.8 4.2 2.3 2v1.3H4V8.7l2.3-2-.8-4.2ZM8 10v4"
      stroke="currentColor"
      strokeWidth="1.25"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconPinFilled: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="currentColor" className={className}>
    <path d="M5.2 2.2h5.6l-.9 4.4 2.4 2.1v1.4H8.6V14H7.4v-3.9H3.7V8.7l2.4-2.1-.9-4.4Z" />
  </svg>
);

export const IconPlay: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="currentColor" className={className}>
    <path d="M4.2 2.8L13 8L4.2 13.2V2.8Z" />
  </svg>
);

export const IconStop: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="currentColor" className={className}>
    <rect x="3.5" y="3.5" width="9" height="9" rx="1.5" />
  </svg>
);

export const IconX: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path d="M4 4L12 12M12 4L4 12" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
  </svg>
);

export const IconSettings: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <circle cx="8" cy="8" r="2.2" stroke="currentColor" strokeWidth="1.3" />
    <path
      d="M8 2v1.6M8 12.4V14M2 8h1.6M12.4 8H14M3.7 3.7l1.1 1.1M11.2 11.2l1.1 1.1M12.3 3.7l-1.1 1.1M4.8 11.2l-1.1 1.1"
      stroke="currentColor"
      strokeWidth="1.3"
      strokeLinecap="round"
    />
  </svg>
);

export const IconWinMinimize: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 12 12" fill="none" className={className}>
    <line x1="2" y1="6.5" x2="10" y2="6.5" stroke="currentColor" strokeWidth="1.15" />
  </svg>
);

export const IconWinMaximize: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 12 12" fill="none" className={className}>
    <rect x="2.2" y="2.2" width="7.6" height="7.6" stroke="currentColor" strokeWidth="1.15" />
  </svg>
);

export const IconWinRestore: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 12 12" fill="none" className={className}>
    <rect x="2" y="3.6" width="6.4" height="6.4" stroke="currentColor" strokeWidth="1.15" />
    <path d="M3.8 3.6V2H10v6.2H8.4" stroke="currentColor" strokeWidth="1.15" />
  </svg>
);

export const IconWinClose: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 12 12" fill="none" className={className}>
    <path d="M2.5 2.5L9.5 9.5M9.5 2.5L2.5 9.5" stroke="currentColor" strokeWidth="1.15" />
  </svg>
);

export const IconSort: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M2.5 4.5H13.5M4.5 8H11.5M6.5 11.5H9.5"
      stroke="currentColor"
      strokeWidth="1.35"
      strokeLinecap="round"
    />
  </svg>
);

export const IconCheck: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M3.2 8.4L6.4 11.5L12.8 4.8"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconEmbed: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <rect x="1.75" y="2.5" width="12.5" height="11" rx="2" stroke="currentColor" strokeWidth="1.3" />
    <line x1="6.2" y1="2.5" x2="6.2" y2="13.5" stroke="currentColor" strokeWidth="1.3" />
    <path
      d="M8.7 6.2L11.2 8L8.7 9.8"
      stroke="currentColor"
      strokeWidth="1.35"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconBook: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M3 2.75h7.2a2.3 2.3 0 0 1 2.3 2.3v8.2H5.1A2.1 2.1 0 0 0 3 14.2V2.75Z"
      stroke="currentColor"
      strokeWidth="1.3"
      strokeLinejoin="round"
    />
    <path d="M5.6 5.8h4.5M5.6 8.4h3.6" stroke="currentColor" strokeWidth="1.25" strokeLinecap="round" />
  </svg>
);

export const IconManage: React.FC<IconProps> = ({ size = 14, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <rect x="2" y="2.2" width="5" height="5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
    <rect x="9" y="2.2" width="5" height="5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
    <rect x="2" y="9" width="5" height="5" rx="1.2" stroke="currentColor" strokeWidth="1.3" />
    <path d="M11.5 9.2v4.6M9.2 11.5h4.6" stroke="currentColor" strokeWidth="1.35" strokeLinecap="round" />
  </svg>
);

export const IconArrowLeft: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M12.5 8H3.8M7.3 4.3L3.6 8l3.7 3.7"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconExternal: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M9.5 2.5h4v4M13.3 2.7L7.4 8.6M12.5 9.2v3.1c0 .7-.5 1.2-1.2 1.2H3.7c-.7 0-1.2-.5-1.2-1.2V4.7c0-.7.5-1.2 1.2-1.2h3.1"
      stroke="currentColor"
      strokeWidth="1.3"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconTerminal: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <rect x="1.75" y="2.75" width="12.5" height="10.5" rx="2" stroke="currentColor" strokeWidth="1.3" />
    <path
      d="M4.6 6.2L6.8 8L4.6 9.8M8.2 9.8H11.2"
      stroke="currentColor"
      strokeWidth="1.3"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconCopy: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <rect x="5.2" y="5.2" width="8.3" height="8.3" rx="1.6" stroke="currentColor" strokeWidth="1.3" />
    <path
      d="M3.8 10.6H3.5C2.8 10.6 2.3 10.1 2.3 9.4V3.5C2.3 2.8 2.8 2.3 3.5 2.3H9.4C10.1 2.3 10.6 2.8 10.6 3.5V3.8"
      stroke="currentColor"
      strokeWidth="1.3"
      strokeLinecap="round"
    />
  </svg>
);

export const IconLocate: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <circle cx="8" cy="8" r="4.2" stroke="currentColor" strokeWidth="1.3" />
    <circle cx="8" cy="8" r="1.4" fill="currentColor" />
    <path
      d="M8 1.8V3.6M8 12.4V14.2M1.8 8H3.6M12.4 8H14.2"
      stroke="currentColor"
      strokeWidth="1.3"
      strokeLinecap="round"
    />
  </svg>
);

export const IconStar: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M8 2.2L9.75 5.75L13.65 6.32L10.82 9.07L11.49 12.95L8 11.12L4.51 12.95L5.18 9.07L2.35 6.32L6.25 5.75L8 2.2Z"
      stroke="currentColor"
      strokeWidth="1.25"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconStarFilled: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="currentColor" className={className}>
    <path d="M8 1.9L9.88 5.7L14.08 6.31L11.04 9.27L11.76 13.45L8 11.47L4.24 13.45L4.96 9.27L1.92 6.31L6.12 5.7L8 1.9Z" />
  </svg>
);

export const IconArrowRight: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M3.5 8H12.2M8.7 4.3L12.4 8l-3.7 3.7"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconBuild: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M10.2 3.1a3.2 3.2 0 0 0-3.9 4.3L2.6 11.1a1.3 1.3 0 1 0 1.85 1.85l3.7-3.7a3.2 3.2 0 0 0 4.3-3.9L10.7 7.1 8.9 5.3l1.3-2.2Z"
      stroke="currentColor"
      strokeWidth="1.25"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconFilter: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M2.4 3.4H13.6L9.4 8.2V12.2L6.6 13.4V8.2L2.4 3.4Z"
      stroke="currentColor"
      strokeWidth="1.3"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconDownload: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M8 2.4V10.4M4.8 7.5L8 10.7L11.2 7.5M2.6 12.8H13.4"
      stroke="currentColor"
      strokeWidth="1.35"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconShieldCheck: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M8 1.9L13.1 4V7.8C13.1 10.9 10.9 13.1 8 14.1C5.1 13.1 2.9 10.9 2.9 7.8V4L8 1.9Z"
      stroke="currentColor"
      strokeWidth="1.3"
      strokeLinejoin="round"
    />
    <path
      d="M5.6 8.1L7.3 9.8L10.6 6.4"
      stroke="currentColor"
      strokeWidth="1.35"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);

export const IconSparkles: React.FC<IconProps> = ({ size = 13, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M8 2.2L9.2 5.9L12.9 7.1L9.2 8.3L8 12L6.8 8.3L3.1 7.1L6.8 5.9L8 2.2Z"
      stroke="currentColor"
      strokeWidth="1.25"
      strokeLinejoin="round"
    />
    <path
      d="M12.7 10.6L13.2 12L14.6 12.5L13.2 13L12.7 14.4L12.2 13L10.8 12.5L12.2 12L12.7 10.6Z"
      fill="currentColor"
    />
  </svg>
);

export const IconChevronDown: React.FC<IconProps> = ({ size = 12, className }) => (
  <svg width={size} height={size} viewBox="0 0 16 16" fill="none" className={className}>
    <path
      d="M4.2 6.2L8 10L11.8 6.2"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
);
