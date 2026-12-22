import "@web/components/Suspense/loading.css";

const MONTHS = [18, 26, 23, 38, 47, 62];

/** Each month stands a little higher than the one before. */
export function AppLoading({ label = "Opening NetworthDB" }: { label?: string }) {
  return (
    <div role="status" className="app-loading">
      <svg aria-hidden="true" className="app-loading-art" viewBox="0 0 120 80">
        {MONTHS.map((height, month) => (
          <rect
            key={height}
            className="art-accent art-rise"
            x={11 + month * 17}
            y={70 - height}
            width={12}
            height={height}
            rx={2}
            style={{ animationDelay: `${month * 0.14}s` }}
          />
        ))}
        <rect className="art-line" x={4} y={72} width={112} height={2} rx={1} />
      </svg>
      {label}
    </div>
  );
}
