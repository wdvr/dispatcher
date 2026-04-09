import { useTerminalStore } from "../../stores/useTerminalStore";

const GREEN = "#00c853";
const BROWN = "#8b6b3f";
const GRAY = "#7b8794";
const RED = "#e53935";

export function StatusDot({ terminalId }: { terminalId: string }) {
  const hasDetectedActivity = useTerminalStore((state) => state.sessions[terminalId]?.hasDetectedActivity ?? false);
  const isNeedsAttention = useTerminalStore((state) => state.sessions[terminalId]?.isNeedsAttention ?? false);
  const isPossiblyDone = useTerminalStore((state) => state.sessions[terminalId]?.isPossiblyDone ?? false);
  const isLongInactive = useTerminalStore((state) => state.sessions[terminalId]?.isLongInactive ?? false);
  const claudeStatus = useTerminalStore((state) => state.sessions[terminalId]?.claudeStatus ?? null);

  // Claude status overrides default behavior when terminal is idle
  const isClaudeNeedsInput = claudeStatus === "needs_input" || claudeStatus === "error";
  const isClaudeDone = claudeStatus === "done";

  let backgroundColor: string;
  let className: string;

  if (isClaudeNeedsInput && !isNeedsAttention) {
    // Claude stopped and needs user input — red pulse
    backgroundColor = RED;
    className = "status-dot status-dot-pulsing-red";
  } else if (isClaudeDone && !isNeedsAttention && (isPossiblyDone || isLongInactive)) {
    // Claude finished successfully — grey
    backgroundColor = GRAY;
    className = "status-dot";
  } else if (!hasDetectedActivity) {
    backgroundColor = GRAY;
    className = "status-dot";
  } else if (isNeedsAttention) {
    backgroundColor = GREEN;
    className = "status-dot status-dot-pulsing";
  } else if (isLongInactive) {
    backgroundColor = GRAY;
    className = "status-dot";
  } else if (isPossiblyDone) {
    backgroundColor = isClaudeDone ? GRAY : BROWN;
    className = "status-dot";
  } else {
    backgroundColor = GREEN;
    className = "status-dot";
  }

  return (
    <span
      className={className}
      style={{ backgroundColor }}
    />
  );
}
