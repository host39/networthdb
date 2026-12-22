export function Failure({ text }: { text?: string }) {
  if (!text) return null;
  return (
    <p role="alert" className="mt-3 rounded-[3px] bg-alert-soft px-3 py-2 text-alert">
      {text}
    </p>
  );
}
