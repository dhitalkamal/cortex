#[path = "../common/dead.rs"]
mod dead;

#[path = "../common/entry.rs"]
mod entry;

#[path = "../common/problems.rs"]
mod probs;

mod dead_code_go;
mod dead_code_go_files;
mod dead_code_mdx_imports;
mod dead_code_misc;
mod dead_code_possible_in_dead_file;
mod dead_code_python;
mod dead_code_python_hooks;
mod dead_code_python_imports;
mod dead_code_python_module_attrs;
mod dead_code_rust;
mod dead_code_script_refs;
mod dead_code_script_refs_edges;
mod dead_code_ts;
mod dead_code_ts_aliased_imports;
mod dead_code_ts_export_from;
mod dead_code_ts_namespace_imports;
mod dead_code_ts_reexports;
mod entry_points_go;
mod entry_points_next_nested;
mod entry_points_order;
mod entry_points_python;
mod entry_points_rust;
mod entry_points_ts;
mod entry_points_ts_dist;
mod problems_cycles;
mod problems_dead;
mod problems_hot_spots;
mod problems_misc;
mod problems_oversized;
