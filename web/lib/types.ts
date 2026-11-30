// Field names mirror docs/ARCHITECTURE.md §6 exactly (snake_case).

export type Act = {
  act_id: string;
  path: string;
  title: string;
  short_title: string;
  enacted: string;
  enforced: string;
  status: string;
  branch: string;
  latest_commit: string;
  gazette_ref: string;
  source_url: string;
  amending_act: string;
  aliases: string[];
};

export type TocItem = {
  id: string;
  section_num: string;
  heading: string;
  order_index: number;
};

export type Section = {
  id: string;
  act_id: string;
  commit_sha: string;
  section_num: string;
  heading: string;
  body_md: string;
  order_index: number;
};

export type Revision = {
  commit_sha: string;
  act_id: string;
  branch: string;
  enforced_date: string;
  amending_act: string;
  gazette_ref: string;
  bill_url: string;
  message: string;
  parent_sha: string;
  commit_date: string;
};

export type WordChange = {
  op: "equal" | "insert" | "delete";
  value: string;
};

export type DiffSection = {
  section_num: string;
  heading: string;
  status: "same" | "added" | "removed" | "changed";
  from_body: string;
  to_body: string;
  words: WordChange[];
};

export type SearchHit = {
  act_id: string;
  path: string;
  title: string;
  short_title: string;
  status: string;
  branch: string;
  section_num: string;
  heading: string;
  snippet: string;
  match_type: "title" | "alias" | "number" | "fulltext";
};

export type SearchResponse = {
  query: string;
  branch: string;
  results: SearchHit[];
};

export type ActsResponse = {
  acts: Act[];
  total: number;
  limit: number;
  offset: number;
};

export type ActDetailResponse = {
  act: Act;
  toc: TocItem[];
  sections: Section[];
  revisions: Revision[];
};

export type RevisionResponse = {
  act: Act;
  revision: Revision;
  toc: TocItem[];
  sections: Section[];
};

export type DiffResponse = {
  act_id: string;
  from: Revision | null;
  to: Revision | null;
  sections: DiffSection[];
};

export type AmendmentsResponse = {
  branch: string;
  amendments: Revision[];
  total: number;
  limit: number;
  offset: number;
};

export type SectionHistoryEntry = {
  commit_sha: string;
  prev_commit_sha: string;
  change_type: string;
  content_hash: string;
  enforced_date: string;
  amending_act: string;
  gazette_ref: string;
  message: string;
  commit_date: string;
  heading: string;
  from_body: string;
  to_body: string;
  words: WordChange[];
};

export type SectionHistoryResponse = {
  act_id: string;
  section_num: string;
  revisions: SectionHistoryEntry[];
};

export type CrosswalkPair = {
  ipc_section: string;
  bns_section: string;
  topic: string;
  notes: string;
  ipc_text: string;
  bns_text: string;
  ipc_act_id: string;
  bns_act_id: string;
  ipc_source?: string;
  bns_source?: string;
};

export type CrosswalkResponse = {
  mappings: CrosswalkPair[];
  total: number;
};
