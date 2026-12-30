// The app's own question dialog (dialogs.ts): a heading, the question, "Don't ask again" when it can be turned off,
// and Cancel beside the button that says what happens.
import { useEffect, useRef, useState } from "react";
import { answer, useQuestion } from "../dialogs";
import { Modal } from "./Modal";
import "./Confirm.css";

export default function ConfirmHost() {
  const q = useQuestion();
  const [dontAsk, setDontAsk] = useState(false);
  const yes = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    setDontAsk(false);
    // the safe choice has the focus for a destructive one, the action for the rest
    if (q && !q.danger) yes.current?.focus();
  }, [q]);
  if (!q) return null;
  return (
    <Modal title={q.title} onClose={() => answer(false)} className={`confirm ${q.danger ? "confirm-danger" : ""}`} describedBy="confirm-text">
      <p className="confirm-text" id="confirm-text">{q.text}</p>
      <footer className="confirm-foot">
        {q.key && (
          <label className="confirm-skip">
            <input type="checkbox" checked={dontAsk} onChange={(e) => setDontAsk(e.target.checked)} />
            Don't ask again
          </label>
        )}
        {!q.notice && (
          <button className="button" onClick={() => answer(false)}>
            Cancel
          </button>
        )}
        <button ref={yes} className={`button ${q.danger ? "button-danger" : "button-primary"}`} onClick={() => answer(true, dontAsk)}>
          {q.yes}
        </button>
      </footer>
    </Modal>
  );
}
