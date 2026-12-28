//! Discover Windows test packages. Use GitHub metadata as the integrity source.
use reqwest::blocking::Client;
use serde::Deserialize;
use serde_json::Value;

const REPO: &str = "hocineND/SubLoader";
const PACKAGE: &str = "SubLoader-Windows-x64";

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Build {
    pub run: u64,
    pub sha: String,
    pub number: u64,
    pub artifact: super::Asset,
}

// Require the two list envelopes, but decode each entry independently. For
// example, a deleted fork can leave a null head_repository on an unrelated run.
#[derive(Deserialize)]
pub(super) struct Runs {
    workflow_runs: Vec<Value>,
}

#[derive(Deserialize)]
pub(super) struct Artifacts {
    artifacts: Vec<Value>,
}

#[derive(Deserialize)]
struct Repo {
    id: u64,
    full_name: String,
}

#[derive(Deserialize)]
struct Run {
    id: u64,
    run_number: u64,
    repository: Repo,
    head_repository: Repo,
    head_branch: String,
    head_sha: String,
    event: String,
    path: String,
    status: String,
    conclusion: String,
}

impl Run {
    fn eligible(&self) -> bool {
        self.id > 0
            && self.run_number > 0
            && self.repository.id > 0
            && self.repository.id == self.head_repository.id
            && self.repository.full_name.eq_ignore_ascii_case(REPO)
            && self.head_repository.full_name.eq_ignore_ascii_case(REPO)
            && self.head_branch == "dev"
            && self.head_sha.len() == 40
            && self.head_sha.bytes().all(|b| b.is_ascii_hexdigit())
            && matches!(self.event.as_str(), "push" | "workflow_dispatch")
            && self.path == ".github/workflows/ci.yml"
            && self.status == "completed"
            && self.conclusion == "success"
    }
}

#[derive(Deserialize)]
struct Artifact {
    id: u64,
    name: String,
    size_in_bytes: u64,
    digest: Option<String>,
    expired: bool,
    workflow_run: Source,
}

#[derive(Deserialize)]
struct Source {
    id: u64,
    repository_id: u64,
    head_repository_id: u64,
    head_branch: String,
    head_sha: String,
}

impl Artifact {
    fn matches(&self, run: &Run) -> bool {
        let source = &self.workflow_run;
        self.id > 0
            && self.name == PACKAGE
            && self.size_in_bytes > 0
            && !self.expired
            && source.id == run.id
            && source.repository_id == run.repository.id
            && source.head_repository_id == run.head_repository.id
            && source.head_branch == run.head_branch
            && source.head_sha.eq_ignore_ascii_case(&run.head_sha)
    }
}

pub(super) fn select(runs: Runs, artifacts: Artifacts) -> Option<Build> {
    let packages: Vec<_> = artifacts
        .artifacts
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Artifact>(v).ok())
        .collect();
    runs.workflow_runs
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Run>(v).ok())
        .filter(|run| run.eligible() && packages.iter().any(|a| a.matches(run)))
        .max_by_key(|run| run.id)
        .map(|run| {
            let a = packages.iter().find(|a| a.matches(&run)).unwrap();
            Build {
                artifact: super::Asset {
                    id: a.id,
                    name: a.name.clone(),
                    size: a.size_in_bytes,
                    digest: a.digest.clone(),
                },
                run: run.id,
                sha: run.head_sha,
                number: run.run_number,
            }
        })
}

pub(super) fn discover(client: &Client) -> Result<Option<Build>, String> {
    let runs = super::metadata(client, "actions/runs?branch=dev&status=success&per_page=20")?;
    let artifacts = super::metadata(
        client,
        "actions/artifacts?per_page=100&name=SubLoader-Windows-x64",
    )?;
    Ok(select(runs, artifacts))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn run(id: u64, number: u64, event: &str) -> Value {
        let repo = json!({"id": 7, "full_name": REPO});
        json!({
            "id": id, "run_number": number, "repository": repo, "head_repository": repo,
            "head_branch": "dev", "head_sha": format!("{id:040x}"), "event": event,
            "path": ".github/workflows/ci.yml", "status": "completed", "conclusion": "success"
        })
    }

    fn package(id: u64) -> Value {
        json!({
            "id": id+1, "name": PACKAGE, "size_in_bytes": 100, "expired": false,
            "workflow_run": {
                "id": id, "repository_id": 7, "head_repository_id": 7,
                "head_branch": "dev", "head_sha": format!("{id:040x}")
            }
        })
    }

    #[test]
    fn newest_packaged_run_by_id_ignores_checks_without_artifacts() {
        let runs = Runs {
            workflow_runs: vec![
                run(100, 25, "push"),
                Value::Null,
                run(300, 3, "push"),
                run(200, 2, "workflow_dispatch"),
            ],
        };
        let artifacts = Artifacts {
            artifacts: vec![package(200), json!({"workflow_run":null}), package(100)],
        };
        assert_eq!(
            select(runs, artifacts),
            Some(Build {
                artifact: super::super::Asset {
                    id: 201,
                    name: PACKAGE.into(),
                    size: 100,
                    digest: None
                },
                run: 200,
                number: 2,
                sha: format!("{:040x}", 200)
            })
        );
        assert!(one(run(100, 25, "push"), package(100)).is_some());
    }

    fn one(run: Value, package: Value) -> Option<Build> {
        select(
            Runs {
                workflow_runs: vec![run],
            },
            Artifacts {
                artifacts: vec![package],
            },
        )
    }

    #[test]
    fn skip_untrusted_or_incomplete_runs() {
        for (path, value) in [
            ("/event", json!("pull_request")),
            ("/path", json!(".github/workflows/release.yml")),
            ("/head_branch", json!("main")),
            ("/conclusion", json!("failure")),
            ("/status", json!("in_progress")),
            ("/head_repository/id", json!(8)),
            ("/head_repository/full_name", json!("other/SubLoader")),
            ("/head_repository", Value::Null),
            ("/repository/full_name", json!("other/SubLoader")),
        ] {
            let mut r = run(20, 1, "push");
            *r.pointer_mut(path).unwrap() = value;
            assert!(one(r, package(20)).is_none(), "{path}");
        }
        let mut r = run(20, 1, "push");
        let mut a = package(20);
        r["head_sha"] = json!("bad");
        a["workflow_run"]["head_sha"] = json!("bad");
        assert!(one(r, a).is_none());
    }

    #[test]
    fn skip_expired_empty_or_unrelated_packages() {
        for (path, value) in [
            ("/expired", json!(true)),
            ("/name", json!("other")),
            ("/id", json!(0)),
            ("/size_in_bytes", json!(0)),
            ("/workflow_run/id", json!(21)),
            ("/workflow_run/head_branch", json!("main")),
            ("/workflow_run/head_sha", json!("a".repeat(40))),
            ("/workflow_run/repository_id", json!(8)),
            ("/workflow_run/head_repository_id", json!(8)),
        ] {
            let mut a = package(20);
            *a.pointer_mut(path).unwrap() = value;
            assert!(one(run(20, 1, "push"), a).is_none(), "{path}");
        }
    }
}
