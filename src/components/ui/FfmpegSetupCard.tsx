import { useState } from "react";
import { Download, Terminal, X } from "lucide-react";
import { useStudioStore } from "../../store/studioStore";
import { StudioButton } from "./StudioButton";

interface FfmpegSetupCardProps {
  compact?: boolean;
}

/**
 * Quiet, zero-friction 1-click FFmpeg installer prompt.
 * Renders NOTHING when FFmpeg is already detected.
 */
export function FfmpegSetupCard({ compact = false }: FfmpegSetupCardProps) {
  const ffmpegStatus = useStudioStore((s) => s.ffmpegStatus);
  const ffmpegInstalling = useStudioStore((s) => s.ffmpegInstalling);
  const ffmpegInstallProgress = useStudioStore((s) => s.ffmpegInstallProgress);
  const ffmpegInstallError = useStudioStore((s) => s.ffmpegInstallError);
  const installFfmpegAutomatically = useStudioStore(
    (s) => s.installFfmpegAutomatically
  );
  const cancelFfmpegInstall = useStudioStore((s) => s.cancelFfmpegInstall);

  const [showManual, setShowManual] = useState(false);

  if (!ffmpegStatus || ffmpegStatus.available) {
    return null;
  }

  return (
    <div
      className={`rounded-[10px] border border-[rgba(216,226,240,0.12)] bg-[#0A1631] ${
        compact ? "p-3" : "p-3.5"
      }`}
    >
      {ffmpegInstalling ? (
        <div className="space-y-2.5">
          <div className="flex items-center justify-between gap-2 text-[12px]">
            <span className="truncate font-medium text-[#D8E2F0]">
              {ffmpegInstallProgress?.detail ?? "Preparing FFmpeg download…"}
            </span>
            <div className="flex shrink-0 items-center gap-2">
              <span className="font-mono-time text-[11px] text-[#B9BFCB]">
                {Math.round(ffmpegInstallProgress?.percent ?? 0)}%
              </span>
              <button
                type="button"
                onClick={() => void cancelFfmpegInstall()}
                title="Cancel FFmpeg download"
                className="inline-flex h-5 w-5 cursor-pointer items-center justify-center rounded-[5px] text-[#B9BFCB] transition-colors hover:bg-[rgba(216,226,240,0.08)] hover:text-[#D8E2F0]"
              >
                <X className="h-3 w-3" strokeWidth={1.75} />
              </button>
            </div>
          </div>

          <div className="h-1.5 w-full overflow-hidden rounded-full bg-[#050B18]">
            <div
              className="h-full rounded-full transition-all duration-140"
              style={{
                width: `${Math.min(100, Math.max(4, ffmpegInstallProgress?.percent ?? 4))}%`,
                background:
                  "linear-gradient(90deg, #1B3A73 0%, #244B91 65%, #D8E2F0 100%)",
              }}
            />
          </div>
        </div>
      ) : (
        <div className="space-y-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2.5">
            <div className="min-w-0">
              <div className="text-[12px] font-medium text-[#D8E2F0]">
                FFmpeg required for recording &amp; export
              </div>
              <div className="mt-0.5 text-[11px] text-[rgba(185,191,203,0.62)]">
                Installs privately to AppData\Local\Silq\bin
              </div>
            </div>

            <StudioButton
              variant="primary"
              size="sm"
              onClick={() => void installFfmpegAutomatically()}
            >
              <Download className="h-[13px] w-[13px]" strokeWidth={1.85} />
              <span>Install FFmpeg Automatically</span>
            </StudioButton>
          </div>

          {ffmpegInstallError && (
            <div className="rounded-[6px] border border-[#DC2626]/35 bg-[#DC2626]/12 px-2.5 py-1.5 text-[11px] text-[#FCA5A5]">
              {ffmpegInstallError}
            </div>
          )}

          <div className="flex items-center justify-between border-t border-[rgba(216,226,240,0.06)] pt-2">
            <button
              type="button"
              onClick={() => setShowManual((v) => !v)}
              className="inline-flex cursor-pointer items-center gap-1.5 text-[11px] text-[rgba(185,191,203,0.58)] transition-colors hover:text-[#D8E2F0]"
            >
              <Terminal className="h-3 w-3" strokeWidth={1.65} />
              <span>{showManual ? "Hide manual install" : "Manual install"}</span>
            </button>
            {showManual && (
              <code className="font-mono-time rounded-[5px] bg-[#050B18] px-2 py-0.5 text-[10.5px] text-[#B9BFCB]">
                winget install Gyan.FFmpeg
              </code>
            )}
          </div>
        </div>
      )}
    </div>
  );
}
