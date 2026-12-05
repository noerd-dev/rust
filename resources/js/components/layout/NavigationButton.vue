<script setup lang="ts">
import { Link } from '@inertiajs/vue3'
import Icon from '../ui/Icon.vue'
import External from '../ui/icons/External.vue'
import { closeSidebarOnMobile, shell } from '../../composables/useShell'
import { opensAsModal, openEntryModal, type NavigationEntry } from './navigation'

/**
 * One entry of a `style: buttons` navigation block.
 */
const props = defineProps<{ entry: NavigationEntry }>()

const activeClass = (): string =>
    props.entry.isActive ? 'border-brand-primary bg-brand-primary/5' : 'border-gray-200 hover:border-gray-400 hover:bg-gray-50'
</script>

<template>
    <div :class="entry.hasTarget ? '' : 'hidden'">
        <template v-if="entry.hasTarget">
            <button
                v-if="opensAsModal(entry)"
                type="button"
                :class="[activeClass(), 'flex w-full cursor-pointer items-center gap-x-3 rounded-xl border p-3 text-left text-gray-900 transition-colors']"
                @click="openEntryModal(entry)"
            >
                <Icon v-if="entry.heroicon" :name="entry.heroicon" class="w-6 h-6 shrink-0 text-gray-700" />
                <div v-show="shell.showSidebar" class="text-sm font-medium">{{ entry.title }}</div>
            </button>
            <component
                :is="entry.external ? 'a' : Link"
                v-else-if="entry.href"
                :href="entry.href"
                :target="entry.external ? '_blank' : undefined"
                :class="[activeClass(), 'flex items-center gap-x-3 rounded-xl border p-3 text-gray-900 transition-colors']"
                @click="closeSidebarOnMobile"
            >
                <Icon v-if="entry.heroicon" :name="entry.heroicon" class="w-6 h-6 shrink-0 text-gray-700" />
                <div v-show="shell.showSidebar" class="text-sm font-medium">
                    {{ entry.title }}
                    <External v-if="entry.external" />
                </div>
            </component>
        </template>
    </div>
</template>
