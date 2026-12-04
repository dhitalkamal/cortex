#[path = "../common/graph.rs"]
mod graph;

#[path = "../common/proj.rs"]
mod proj;

mod assoc_binding_goto;
mod blanket_impl_methods;
mod bound_dispatch_goto;
mod bound_dispatch_tuples;
mod bound_dispatch_usages;
mod determinism_across_loads;
mod edit_reports;
mod fields_navigation_only;
mod generic_type_receivers;
mod gitignore_walk;
mod inherent_first;
mod inherits_type_args;
mod inline_mod_super_import;
mod into_from_impl;
mod keyword_uses;
mod lib_bin_modules;
mod lifetime_goto;
mod load_project;
mod macro_call_not_fn;
mod macro_name_goto;
mod manifest;
mod manifest_corrupt;
mod member_dependencies;
mod member_lookup_rename;
mod method_maybe_usages;
mod misparsed_impl_scope;
mod module_goto;
mod pattern_bindings_goto;
mod ref_return_chains;
mod same_name_types;
mod save;
mod scoped_param_types;
mod self_goto;
mod self_import_rename;
mod struct_field_goto;
mod trait_assoc_types;
mod variant_field_pooling;
mod walk_configs;
mod wrapper_ops_goto;
