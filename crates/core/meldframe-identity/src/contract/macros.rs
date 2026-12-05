//! `store_contract!`: the macro that runs every contract case as a test against one adapter.

/// Generate one `#[test]` per contract case, each against a store from `$make` (`fn() -> Option<impl IdentityStore>`).
/// A test file that runs under WASM needs `use wasm_bindgen_test::wasm_bindgen_test as test;` on `wasm32` first.
#[macro_export]
macro_rules! store_contract {
    ($make:path) => {
        $crate::store_contract!(@each $make,
            an_unlisted_subject_is_refused_and_nothing_is_created,
            a_listed_subject_signs_in_and_gets_a_person_and_one_personal_workspace,
            a_second_sign_in_finds_the_same_person_and_workspace_and_creates_nothing,
            the_same_subject_at_another_issuer_is_another_person,
            allowing_a_subject_twice_is_one_entry,
            an_existing_person_signs_in_again_whatever_the_policy_says,
            open_signup_admits_anyone_up_to_the_cap,
            two_people_do_not_share_a_workspace,
            ids_that_are_taken_are_refused_and_nothing_is_overwritten,
            the_display_name_is_made_safe_capped_and_never_empty,
            a_disabled_person_cannot_sign_in_and_disabling_twice_keeps_the_first_time,
            disabling_an_unknown_person_is_refused,
            disabling_refuses_a_time_past_what_can_be_stored,
            a_session_begins_and_is_found_with_its_record,
            an_unknown_session_is_not_found,
            a_session_is_refused_for_a_workspace_the_person_is_not_a_member_of,
            a_session_is_refused_for_an_unknown_or_a_disabled_person,
            a_session_name_that_exists_is_refused_even_when_it_has_ended,
            the_idle_limit_is_reached_at_the_instant,
            the_absolute_limit_is_reached_at_the_instant_whatever_the_use,
            touch_moves_the_last_use_forward_and_never_back,
            touch_never_brings_an_ended_or_expired_session_back,
            the_eleventh_session_ends_the_oldest,
            the_oldest_is_by_the_time_it_began_not_by_its_use,
            sessions_that_begin_in_one_millisecond_end_in_the_order_they_began,
            sessions_that_are_over_their_limits_do_not_count_toward_the_ten,
            the_ten_are_counted_for_each_person,
            a_session_that_began_ahead_of_the_clock_is_live_only_within_the_skew,
            sessions_that_began_ahead_of_the_clock_still_hold_a_slot_of_the_ten,
            ending_a_session_is_once,
            signing_out_everywhere_names_what_it_ended_and_touches_nobody_else,
            a_logout_by_session_id_ends_those_sessions,
            a_logout_by_subject_and_session_id_ends_only_that_persons_session,
            a_logout_by_subject_ends_every_session_of_that_person,
            a_logout_that_matches_no_session_ends_every_session_of_the_subject,
            a_logout_with_no_target_is_refused_and_ends_nothing,
            a_logout_is_scoped_to_its_issuer_and_ends_nothing_it_cannot_name,
            disabling_a_person_ends_their_sessions,
            purge_removes_what_ended_or_passed_a_limit_and_frees_the_name,
            an_attempt_is_read_back_whole_and_once,
            an_attempt_name_that_is_taken_is_refused_and_the_first_stays,
            an_expired_attempt_is_given_back_once,
            the_thousand_and_first_live_attempt_is_refused,
            attempts_that_are_no_longer_live_do_not_count_toward_the_cap,
            an_attempt_from_far_ahead_of_the_clock_does_not_count_toward_the_cap,
            an_attempt_ahead_of_the_clock_by_the_leeway_counts_toward_the_cap,
            a_token_of_a_subject_with_no_person_requires_sign_in,
            a_token_of_a_disabled_person_is_refused,
            the_first_token_of_a_client_makes_a_pending_grant,
            the_label_is_the_clients_name_made_safe_or_the_start_of_its_id,
            a_later_token_of_the_client_finds_the_pending_grant_and_makes_no_new_row,
            two_clients_are_two_grants,
            the_same_client_for_two_people_is_two_grants,
            a_ticket_id_that_is_taken_is_refused_and_writes_nothing,
            approving_makes_the_grant_active_with_the_chosen_cap,
            another_persons_grant_is_unknown_for_every_act,
            a_grant_in_the_wrong_state_is_refused_with_its_state,
            an_active_grant_writes_its_last_use_at_most_once_a_minute,
            denying_a_pending_grant_owes_no_call_and_the_pair_stays_denied,
            disabling_a_person_revokes_their_live_grants,
            a_person_has_at_most_twenty_live_grants,
            a_deny_belongs_to_its_pair,
            revoking_an_active_grant_queues_the_call_at_once,
            revoking_twice_changes_nothing,
            due_revokes_come_earliest_first_and_only_when_due,
            a_confirmed_revoke_is_final,
            an_answer_for_a_grant_that_owes_no_call_changes_nothing,
            an_answer_that_is_not_a_confirmation_backs_off_and_gives_up_after_a_day,
            a_confirmation_never_precedes_the_revoke_it_confirms,
            the_person_may_force_a_retry_of_a_failed_or_queued_call,
            allow_again_cancels_a_call_that_gave_up,
            revoke_then_a_provider_error_then_a_refresh_is_still_refused,
            a_refresh_minted_before_the_confirmation_is_refused_after_it,
            a_token_from_before_the_revoke_never_acts_as_a_later_grant,
            allow_again_refuses_a_token_minted_before_and_accepts_one_minted_after,
            allow_again_while_a_grant_is_pending_approves_it,
            allow_again_lifts_a_deny,
            allow_again_refuses_a_grant_that_is_not_revoked_or_a_pair_that_is_active,
            allow_again_cancels_every_call_still_owed_for_the_pair,
            an_allow_again_that_is_refused_cancels_nothing,
            allow_again_keeps_the_label_unless_a_name_is_given,
            a_second_revoke_cycle_inherits_the_largest_bound,
            a_bound_is_never_before_the_revoke_when_the_clock_went_back,
            every_call_that_takes_a_time_refuses_one_past_what_can_be_stored,
            the_largest_storable_time_is_taken
        );
    };
    (@each $make:path, $($case:ident),+) => {
        $(
            #[test]
            fn $case() {
                match $make() {
                    Some(mut store) => $crate::contract::$case(&mut store),
                    None if ::std::env::var_os("MELDFRAME_REQUIRE_PG").is_some() => {
                        panic!("MELDFRAME_REQUIRE_PG is set but the identity backend is not available")
                    }
                    None => eprintln!("SKIPPED {}: the identity backend is not available", stringify!($case)),
                }
            }
        )+
    };
}
