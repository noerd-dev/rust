<script setup lang="ts">
import { Link } from '@inertiajs/vue3'
import Icon from '../ui/Icon.vue'
import External from '../ui/icons/External.vue'
import Plus from '../ui/icons/Plus.vue'
import { __ } from '../../runtime/i18n'
import { closeSidebarOnMobile, shell } from '../../composables/useShell'
import { opensAsModal, openEntryModal, openNewModal, type NavigationEntry } from './navigation'

/**
 * One list entry of the sidebar navigation:
 * a modal opener, a link or a route link with the optional "+" create button.
 */
defineProps<{ entry: NavigationEntry }>()
</script>

<template>
    <li :class="[entry.hasTarget ? '' : 'hidden', entry.isActive ? 'bg-brand-primary/5' : '', 'flex group hover:bg-brand-navi-hover rounded-lg pr-1']">
        <template v-if="entry.hasTarget">
            <button
                v-if="opensAsModal(entry)"
                type="button"
                class="border-l-2 cursor-pointer border-transparent pl-3 group flex gap-x-1 text-gray-900 p-1.5 px-1 text-sm"
                @click="openEntryModal(entry)"
            >
                <Icon v-if="entry.heroicon" :name="entry.heroicon" class="w-4 h-4 mr-2 text-gray-800" />
                <div v-show="shell.showSidebar">{{ entry.title }}</div>
            </button>
            <template v-if="entry.isLink && entry.href">
                <a
                    v-if="entry.external"
                    :href="entry.href"
                    target="_blank"
                    :class="[entry.isActive ? 'border-brand-primary!' : '', 'border-l-2 -ml-6 pl-9 group-hover:border-gray-500 border-transparent group flex gap-x-1 text-gray-900 p-1.5 px-1 text-sm']"
                    @click="closeSidebarOnMobile"
                >
                    <Icon v-if="entry.heroicon" :name="entry.heroicon" class="w-4 h-4 mr-2 text-gray-800" />
                    <div v-show="shell.showSidebar">
                        {{ entry.title }}
                        <External />
                    </div>
                </a>
                <Link
                    v-else
                    :href="entry.href"
                    :class="[entry.isActive ? 'border-brand-primary!' : '', 'border-l-2 -ml-6 pl-9 group-hover:border-gray-500 border-transparent group flex gap-x-1 text-gray-900 p-1.5 px-1 text-sm']"
                    @click="closeSidebarOnMobile"
                >
                    <Icon v-if="entry.heroicon" :name="entry.heroicon" class="w-4 h-4 mr-2 text-gray-800" />
                    <div v-show="shell.showSidebar">{{ entry.title }}</div>
                </Link>
            </template>
            <template v-else-if="!opensAsModal(entry) && entry.href">
                <component
                    :is="entry.external ? 'a' : Link"
                    :href="entry.href"
                    :target="entry.external ? '_blank' : undefined"
                    :class="[entry.isActive ? 'border-brand-primary! ' : '', 'flex-1 border-l-2 -ml-6 pl-9 group-hover:border-gray-500 border-transparent group flex gap-x-1 text-gray-900 p-1.5 px-1 text-sm']"
                    @click="closeSidebarOnMobile"
                >
                    <Icon v-if="entry.heroicon" :name="entry.heroicon" class="w-4 h-4 mr-2 text-gray-800" />
                    <div v-show="shell.showSidebar">
                        {{ entry.title }}
                        <External v-if="entry.external" />
                    </div>
                </component>

                <button
                    v-if="entry.newRoute || entry.newComponent"
                    v-show="shell.showSidebar"
                    type="button"
                    :aria-label="__('New Entry')"
                    class="ml-auto my-auto border-gray-300 border hover:bg-gray-200 flex h-6 px-1.5 text-sm text-center rounded-lg items-center justify-center"
                    @click="openNewModal(entry)"
                >
                    <div class="m-auto">
                        <Plus class="w-3! h-3!" />
                    </div>
                </button>
            </template>
        </template>
    </li>
</template>
