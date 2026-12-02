import { LinkButton } from "../../design-system/Button";
import { PageHeader } from "../../design-system/layout";
import { usePageTitle } from "../../shared/usePageTitle";

export function NotFoundPage() {
  usePageTitle("Page not found");
  return (
    <>
      <PageHeader
        title="Page not found"
        description="The requested administration route does not exist. It may have been renamed or the link may be incomplete."
      />
      <div className="panel">
        <div className="panel-body">
          <p className="muted-block">
            No data request was made. Use the navigation to reach an implemented route.
          </p>
          <div className="button-row" style={{ marginTop: 14 }}>
            <LinkButton to="/" variant="primary">
              Go to overview
            </LinkButton>
            <LinkButton to="/library/tracks">Browse Tracks</LinkButton>
            <LinkButton to="/system/status">System status</LinkButton>
          </div>
        </div>
      </div>
    </>
  );
}
