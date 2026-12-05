<script setup lang="ts">
import { computed, inject } from 'vue'
import { Link } from '@inertiajs/vue3'
import { ACTION_MENU_KEY } from './context'

/**
 * One entry of an action menu: a link when `href` is given (an Inertia visit
 * with `navigate`), a button otherwise. Closes the enclosing menu on click.
 */
const props = withDefaults(defineProps<{ href?: string | null; navigate?: boolean; active?: boolean }>(), { href: null, navigate: false, active: false })

const menu = inject(ACTION_MENU_KEY, null)

const classes = computed(
    () =>
        'flex w-full cursor-pointer items-center gap-2 px-4 py-2 text-left text-sm hover:bg-gray-50 focus:bg-gray-50 focus:outline-hidden ' +
        (props.active ? 'font-semibold text-gray-900' : 'font-normal text-gray-700'),
)

function close(): void {
    menu?.close()
}
</script>

<template>
    <Link v-if="href && navigate" :href="href" role="menuitem" tabindex="-1" :class="classes" @click="close"><slot /></Link>
    <a v-else-if="href" :href="href" role="menuitem" tabindex="-1" :class="classes" @click="close"><slot /></a>
    <button v-else type="button" role="menuitem" tabindex="-1" :class="classes" @click="close"><slot /></button>
</template>
