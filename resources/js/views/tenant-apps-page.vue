<script setup lang="ts">
import { computed, ref } from 'vue'
import { Bars3Icon } from '@heroicons/vue/24/outline'
import { useScreen } from '../composables/useScreen'
import { useSortable } from '../composables/useSortable'
import { __ } from '../runtime/i18n'
import DetailPage from '../components/detail/DetailPage.vue'
import ModalTitle from '../components/detail/ModalTitle.vue'
import AppIcon from '../components/ui/AppIcon.vue'
import Button from '../components/ui/Button.vue'

interface TenantAppEntry {
    id: number
    title: string
    icon: string | null
    name: string
    is_hidden?: boolean
}

/**
 * Setup → Assigned Apps: reorder and hide the tenant's apps; a super admin
 * also assigns and removes them (canAssignApps comes from the server).
 */
const screen = useScreen()
const assignedApps = computed<TenantAppEntry[]>(() => (screen.state.assignedApps as TenantAppEntry[] | undefined) ?? [])
const availableApps = computed<TenantAppEntry[]>(() => (screen.state.availableApps as TenantAppEntry[] | undefined) ?? [])
const canAssignApps = computed(() => !!screen.props.value.canAssignApps)

const sortList = ref<HTMLElement | null>(null)
useSortable(sortList, (item, position) => void screen.call('appSort', Number(item), position))

// Ask first, then call the action.
function confirmCall(message: string, method: string, appId: number): void {
    if (window.confirm(message)) {
        void screen.call(method, appId)
    }
}
</script>

<template>
    <DetailPage>
        <template #header>
            <ModalTitle>
                {{ __('Assigned Apps') }}
            </ModalTitle>
        </template>

        <div class="max-w-3xl py-8">
            <div v-if="assignedApps.length > 0" ref="sortList" class="space-y-2">
                <div
                    v-for="app in assignedApps"
                    :key="`assigned-${app.id}`"
                    :data-sort-item="app.id"
                    :class="['bg-gray-100 rounded-lg p-4 flex items-center gap-4', { 'opacity-50': app.is_hidden }]"
                >
                    <button type="button" :aria-label="__('Reorder')" class="cursor-grab active:cursor-grabbing">
                        <Bars3Icon class="w-5 h-5 text-gray-500" />
                    </button>

                    <div class="flex items-center gap-3 flex-1 min-w-0">
                        <div v-if="app.icon" class="w-6 h-6 shrink-0">
                            <AppIcon :icon="app.icon" class="stroke-black border-transparent" />
                        </div>
                        <span class="font-medium truncate">{{ app.title }}</span>
                    </div>

                    <Button
                        variant="icon"
                        :icon="app.is_hidden ? 'eye-slash' : 'eye'"
                        class="shrink-0"
                        @click="
                            confirmCall(
                                app.is_hidden ? __('Are you sure you want to make this app visible?') : __('Are you sure you want to hide this app?'),
                                'toggleHidden',
                                app.id,
                            )
                        "
                    />
                    <Button
                        v-if="canAssignApps"
                        variant="icon"
                        icon="x-mark"
                        class="text-red-500! shrink-0"
                        @click="confirmCall(__('Are you sure you want to remove this app?'), 'toggleApp', app.id)"
                    />
                </div>
            </div>
            <div v-else class="text-gray-500 italic mb-4">{{ __('No apps assigned') }}</div>

            <p v-if="!canAssignApps" class="mt-10 text-sm text-gray-500">{{ __('Only a super admin can assign or remove apps.') }}</p>
            <template v-else>
                <div class="mt-10 mb-6">
                    <div class="text-lg font-semibold">{{ __('Available Apps') }}</div>
                </div>

                <div v-if="availableApps.length > 0" class="space-y-2">
                    <div v-for="app in availableApps" :key="`available-${app.id}`" class="bg-gray-50 rounded-lg p-4 flex items-center gap-4">
                        <div class="flex items-center gap-3 flex-1 min-w-0">
                            <div v-if="app.icon" class="w-6 h-6 shrink-0">
                                <AppIcon :icon="app.icon" class="stroke-black border-transparent" />
                            </div>
                            <span class="font-medium truncate">{{ app.title }}</span>
                        </div>

                        <Button
                            variant="icon"
                            icon="plus"
                            class="text-green-600! shrink-0"
                            @click="confirmCall(__('Are you sure you want to install this app?'), 'toggleApp', app.id)"
                        />
                    </div>
                </div>
                <div v-else class="text-gray-500 italic">{{ __('No more apps available') }}</div>
            </template>
        </div>
    </DetailPage>
</template>
