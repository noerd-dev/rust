<script setup lang="ts">
import { computed } from 'vue'
import { useScreen } from '../composables/useScreen'
import { useModel } from '../composables/useModel'
import { bus } from '../runtime/bus'
import { __ } from '../runtime/i18n'
import DetailPage from '../components/detail/DetailPage.vue'
import ModalTitle from '../components/detail/ModalTitle.vue'
import TabPanels from '../components/detail/TabPanels.vue'
import TabPanel from '../components/detail/TabPanel.vue'
import Button from '../components/ui/Button.vue'
import InputError from '../components/ui/InputError.vue'
import InputLabel from '../components/ui/InputLabel.vue'
import TextInput from '../components/ui/TextInput.vue'

/**
 * Confirms the deletion of a tenant: lists what keeps it, otherwise asks for
 * the tenant's name. Blockers and name come from the server (present()).
 */
const screen = useScreen()
const confirmation = useModel<string>('confirmation')
const tenantName = computed(() => String(screen.props.value.tenantName ?? ''))
const blockers = computed<string[]>(() => (screen.props.value.blockers as string[] | undefined) ?? [])
</script>

<template>
    <DetailPage>
        <template #header>
            <ModalTitle>{{ __('Delete tenant :name?', { name: tenantName }) }}</ModalTitle>
        </template>

        <TabPanels>
            <TabPanel :number="1">
                <div v-if="blockers.length > 0" class="rounded-md bg-red-50 p-4 text-sm text-red-700">
                    <p class="font-medium">{{ __('The tenant cannot be deleted yet:') }}</p>
                    <ul class="mt-2 list-disc pl-5">
                        <li v-for="(reason, index) in blockers" :key="index">{{ reason }}</li>
                    </ul>
                </div>
                <form v-else @submit.prevent="screen.call('deleteTenant')">
                    <p class="text-sm text-gray-600">
                        {{
                            __(
                                'The tenant and all of its data will be permanently deleted. User accounts stay; they only lose their access to this tenant. This cannot be undone.',
                            )
                        }}
                    </p>

                    <div class="mt-6">
                        <InputLabel for="tenant-delete-confirmation" :value="__('Type the name of the tenant to confirm')" />
                        <TextInput
                            id="tenant-delete-confirmation"
                            v-model="confirmation"
                            type="text"
                            autocomplete="off"
                            class="mt-1 block w-full"
                            :placeholder="tenantName"
                        />
                        <InputError :messages="screen.errors.value.confirmation ?? null" class="mt-2" />
                    </div>
                </form>
            </TabPanel>
        </TabPanels>

        <template #footer>
            <div class="ml-auto flex items-center gap-2">
                <Button variant="secondary" @click="bus.dispatch('closeTopModal')">
                    {{ __('Cancel') }}
                </Button>
                <Button v-if="blockers.length === 0" variant="danger" icon="" @click="screen.call('deleteTenant')">
                    {{ __('Delete tenant') }}
                </Button>
            </div>
        </template>
    </DetailPage>
</template>
