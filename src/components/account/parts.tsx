// What the account window, the cloud saves and the online pages are made of.
import type { ReactNode } from "react";
import { createPortal } from "react-dom";
import { useModalClose } from "../../lib/nav";
import type { Request } from "./useRequest";

/** What went wrong, or what was done, above the part it is about. */
export function Said({ req }: { req: Pick<Request, "error" | "notice"> }) {
  return (
    <>
      {req.error && <div className="cloud-bar-err" role="alert">{req.error}</div>}
      {req.notice && <div className="cloud-bar-note" role="status">{req.notice}</div>}
    </>
  );
}

/** A block with its title. */
export function Card({ title, side, className, children }: { title?: ReactNode; side?: ReactNode; className?: string; children: ReactNode }) {
  return (
    <section className={`card${className ? ` ${className}` : ""}`} aria-label={typeof title === "string" ? title : undefined}>
      {title && (side ? <div className="card-head"><h2>{title}</h2>{side}</div> : <h2>{title}</h2>)}
      {children}
    </section>
  );
}

/** A window drawn over the launcher from inside a page. */
export function Portal({ children, onClose }: { children: ReactNode; onClose: () => void }) {
  useModalClose(onClose);
  const host = typeof document !== "undefined" ? (document.querySelector(".app") ?? document.body) : null;
  if (!host) return null;
  return createPortal(
    <>
      <div className="veil" onClick={onClose} />
      {children}
    </>,
    host,
  );
}
