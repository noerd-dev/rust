<script setup lang="ts">
import { computed, ref } from 'vue'
import { CheckIcon, ChevronDownIcon, PlusIcon } from '@heroicons/vue/20/solid'
import { useScreen } from '../../composables/useScreen'
import { __ } from '../../runtime/i18n'
import ActionMenu from '../../components/ui/ActionMenu.vue'
import ActionMenuItem from '../../components/ui/ActionMenuItem.vue'
import ActionMenuSeparator from '../../components/ui/ActionMenuSeparator.vue'
import Button from '../../components/ui/Button.vue'

/**
 * The tenant switcher. Below `lg` the trigger
 * shrinks to its icon; from SEARCH_THRESHOLD tenants on a search field
 * filters the entries in the browser.
 */
interface Tenant {
    id: number
    name: string
}

const screen = useScreen()
const props = computed(() => screen.props.value)
const tenants = computed<Tenant[]>(() => props.value.tenants ?? [])
const query = ref('')

function matches(name: string): boolean {
    const term = query.value.trim().toLowerCase()

    return term === '' || name.toLowerCase().includes(term)
}

const hasMatch = computed(() => tenants.value.some((tenant) => matches(tenant.name)))
</script>

<template>
    <ActionMenu align="left" width="w-56" wrapper-class="relative flex" panel-class="top-full">
        <template #trigger="{ open, toggle }">
            <Button
                variant="pill"
                icon="building-office-2"
                class="relative"
                :aria-expanded="open"
                aria-haspopup="true"
                :title="__('Switch Tenant')"
                @click="
                    () => {
                        if (open) query = ''
                        toggle()
                    }
                "
            >
                <span class="max-w-[12rem] truncate max-lg:sr-only">{{ props.currentTenantName }}</span>
                <ChevronDownIcon class="ml-1 h-4 w-4 shrink-0 max-lg:hidden" aria-hidden="true" />
            </Button>
        </template>

        <!-- The entries scroll inside the panel, so a long list never runs off the screen. -->
        <div>
            <div v-if="props.showSearch" class="border-b border-gray-100 px-2 pt-1 pb-2">
                <input
                    v-model="query"
                    type="search"
                    data-noerd-action-menu-autofocus
                    :placeholder="__('Search')"
                    :aria-label="__('Search tenant')"
                    autocomplete="off"
                    class="block w-full rounded-md border-0 px-2.5 py-1.5 text-sm text-gray-900 ring-1 ring-gray-300 ring-inset placeholder:text-gray-400 focus:ring-2 focus:ring-gray-400 focus:ring-inset"
                />
            </div>

            <div class="max-h-[min(24rem,60vh)] overflow-y-auto overscroll-contain">
                <ActionMenuItem
                    v-for="tenant in tenants"
                    v-show="matches(tenant.name)"
                    :key="`tenant-${tenant.id}`"
                    :active="tenant.id === props.selectedTenantId"
                    class="justify-between"
                    @click="screen.call('switchTenant', tenant.id)"
                >
                    <span class="truncate">{{ tenant.name }}</span>
                    <CheckIcon v-if="tenant.id === props.selectedTenantId" class="h-4 w-4 shrink-0 text-gray-500" aria-hidden="true" />
                </ActionMenuItem>

                <p v-if="props.showSearch" v-show="!hasMatch" class="px-4 py-2 text-sm text-gray-500">{{ __('No results found') }}</p>
            </div>
        </div>

        <template v-if="props.canCreateTenant">
            <ActionMenuSeparator />

            <ActionMenuItem :href="props.createTenantUrl" navigate>
                <PlusIcon class="h-4 w-4 shrink-0" aria-hidden="true" />
                {{ __('New Tenant') }}
            </ActionMenuItem>
        </template>
    </ActionMenu>
</template>
