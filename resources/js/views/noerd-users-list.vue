<script setup lang="ts">
import NoerdList from '../components/list/NoerdList.vue'
import { useScreen } from '../composables/useScreen'

/**
 * `noerd::noerd-users-list`: the generic list plus the notice shown when
 * "Login as user" needs another tenant selected.
 */
const screen = useScreen()
</script>

<template>
    <NoerdList>
        <div v-if="screen.state.impersonationNotice" class="mx-4 mt-3 rounded-md bg-amber-50 px-4 py-2 text-sm text-amber-800" role="alert">
            {{ screen.state.impersonationNotice }}
        </div>
    </NoerdList>
</template>
