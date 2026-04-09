export interface TerminalSession {
  id: string;
  title: string;
  notes: string;
  cwd?: string;
  hasDetectedActivity: boolean;
  lastUserInputAt: number;
  isNeedsAttention: boolean;
  isPossiblyDone: boolean;
  isLongInactive: boolean;
  isRecentlyFocused: boolean;
  claudeStatus: "done" | "needs_input" | "error" | null;
  restoreCommand: string | null;
}
